//! Écritures de l'agent (T010) : jeux, programmes et sessions.

use rusqlite::{OptionalExtension, params};
use tdj_core::model::{Detection, Precision, ProgramState, SourceKind};

use crate::{Error, Result, Store};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProgramId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub i64);

/// Un programme tel que la base le connaît.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub id: ProgramId,
    pub state: ProgramState,
    pub game_id: Option<GameId>,
    /// L'état vient d'une correction : la détection ne le contredit jamais
    /// (principe II).
    pub decided_by_user: bool,
}

/// Début d'une session. Son jeu d'origine est celui du programme à cet
/// instant (data-model.md) : la base le lit elle-même.
#[derive(Debug, Clone)]
pub struct NewSession<'a> {
    pub program_id: ProgramId,
    pub started_at_ms: i64,
    /// Date locale du début, `AAAA-MM-JJ` (FR-054).
    pub local_date: &'a str,
    pub utc_offset_min: i32,
    pub detection: Detection,
    pub precision: Precision,
}

/// Mesures d'une session en cours, à son point de contrôle ou à sa clôture.
#[derive(Debug, Clone, Copy)]
pub struct SessionProgress {
    pub ended_at_ms: i64,
    pub active_ms: i64,
    pub launched_ms: i64,
    pub precision: Precision,
}

impl Store {
    /// Retrouve le jeu lié à un identifiant externe, ou le crée avec ce lien
    /// (FR-003 : un même titre vu deux fois reste un seul jeu).
    pub fn game_for_source(
        &mut self,
        source: SourceKind,
        external_id: &str,
        detected_name: &str,
        now_ms: i64,
    ) -> Result<GameId> {
        let tx = self.conn.transaction()?;
        let existing = tx
            .query_row(
                "SELECT game_id FROM game_source WHERE launcher = ?1 AND external_id = ?2",
                params![source.as_str(), external_id],
                |row| row.get(0),
            )
            .optional()?;
        let id = match existing {
            Some(id) => id,
            None => {
                tx.execute(
                    "INSERT INTO game (detected_name, created_at) VALUES (?1, ?2)",
                    params![detected_name, now_ms],
                )?;
                let id = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, ?2, ?3)",
                    params![id, source.as_str(), external_id],
                )?;
                id
            }
        };
        tx.commit()?;
        Ok(GameId(id))
    }

    /// Retrouve un programme par son identité, ou l'enregistre : comme jeu
    /// de `game` s'il est donné, sinon comme non reconnu (FR-008).
    ///
    /// Un programme déjà connu est rendu tel quel : la détection ne change
    /// jamais un état existant, en particulier une correction ou un
    /// programme écarté.
    pub fn find_or_create_program(
        &self,
        identity: &str,
        display_name: &str,
        game: Option<GameId>,
    ) -> Result<Program> {
        if let Some(program) = self.program_by_identity(identity)? {
            return Ok(program);
        }
        let state = if game.is_some() {
            ProgramState::Game
        } else {
            ProgramState::Unrecognized
        };
        self.conn.execute(
            "INSERT INTO program (identity, display_name, state, game_id) VALUES (?1, ?2, ?3, ?4)",
            params![identity, display_name, state.as_str(), game.map(|g| g.0)],
        )?;
        Ok(Program {
            id: ProgramId(self.conn.last_insert_rowid()),
            state,
            game_id: game,
            decided_by_user: false,
        })
    }

    fn program_by_identity(&self, identity: &str) -> Result<Option<Program>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, state, game_id, decided_by_user FROM program WHERE identity = ?1",
                [identity],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, bool>(3)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(|(id, state, game_id, decided_by_user)| Program {
            id: ProgramId(id),
            // Le CHECK de la table garantit l'une des trois valeurs.
            state: ProgramState::parse(&state).expect("program.state contraint par le schéma"),
            game_id: game_id.map(GameId),
            decided_by_user,
        }))
    }

    /// Ouvre une session à l'instant de lancement, sans durée encore.
    pub fn open_session(&self, session: &NewSession<'_>) -> Result<SessionId> {
        let inserted = self.conn.execute(
            "INSERT INTO session (program_id, origin_game_id, started_at, ended_at, local_date,
                                  utc_offset_min, active_ms, launched_ms, detection, precision, is_open)
             SELECT id, CASE WHEN state = 'game' THEN game_id END, ?2, ?2, ?3, ?4, 0, 0, ?5, ?6, 1
             FROM program WHERE id = ?1",
            params![
                session.program_id.0,
                session.started_at_ms,
                session.local_date,
                session.utc_offset_min,
                session.detection.to_text(),
                session.precision.as_str(),
            ],
        )?;
        if inserted == 0 {
            return Err(Error::UnknownProgram(session.program_id));
        }
        Ok(SessionId(self.conn.last_insert_rowid()))
    }

    /// Point de contrôle d'une session ouverte (toutes les 60 s, R3) : un
    /// arrêt brutal ne perd que ce qui suit le dernier point.
    pub fn checkpoint_session(&self, id: SessionId, progress: &SessionProgress) -> Result<()> {
        self.update_open_session(id, progress, true)
    }

    /// Clôt une session ouverte à la fermeture du programme.
    pub fn close_session(&self, id: SessionId, progress: &SessionProgress) -> Result<()> {
        self.update_open_session(id, progress, false)
    }

    fn update_open_session(
        &self,
        id: SessionId,
        progress: &SessionProgress,
        still_open: bool,
    ) -> Result<()> {
        let updated = self.conn.execute(
            // Une horloge murale qui recule ne place pas la fin avant le début.
            "UPDATE session SET ended_at = MAX(?2, started_at), active_ms = ?3, launched_ms = ?4,
                                precision = ?5, is_open = ?6
             WHERE id = ?1 AND is_open = 1",
            params![
                id.0,
                progress.ended_at_ms,
                progress.active_ms,
                progress.launched_ms,
                progress.precision.as_str(),
                still_open,
            ],
        )?;
        if updated == 0 {
            return Err(Error::SessionNotOpen(id));
        }
        Ok(())
    }

    /// Clôt à leur dernier point de contrôle les sessions restées ouvertes
    /// après un arrêt brutal (FR-007). Rend leur nombre.
    pub fn close_open_sessions(&self) -> Result<usize> {
        Ok(self
            .conn
            .execute("UPDATE session SET is_open = 0 WHERE is_open = 1", [])?)
    }
}

#[cfg(test)]
mod tests {
    use tdj_core::model::Launcher;

    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        (dir, store)
    }

    fn new_session(program_id: ProgramId, started_at_ms: i64) -> NewSession<'static> {
        NewSession {
            program_id,
            started_at_ms,
            local_date: "2026-12-07",
            utc_offset_min: 60,
            detection: Detection::Launcher(Launcher::Steam),
            precision: Precision::Full,
        }
    }

    fn progress(ended_at_ms: i64, active_ms: i64, launched_ms: i64) -> SessionProgress {
        SessionProgress {
            ended_at_ms,
            active_ms,
            launched_ms,
            precision: Precision::Full,
        }
    }

    #[test]
    fn same_source_gives_same_game() {
        let (_dir, mut store) = store();
        let steam = SourceKind::Launcher(Launcher::Steam);
        let a = store.game_for_source(steam, "1145360", "Hades", 1).unwrap();
        let b = store.game_for_source(steam, "1145360", "HADES", 2).unwrap();
        let other = store
            .game_for_source(SourceKind::Catalog, "1145360", "Hades", 3)
            .unwrap();
        assert_eq!(a, b);
        assert_ne!(a, other);
    }

    #[test]
    fn known_program_is_returned_unchanged() {
        let (_dir, mut store) = store();
        let game = store
            .game_for_source(SourceKind::Catalog, "osu", "osu!", 1)
            .unwrap();
        let first = store
            .find_or_create_program("c:/osu!/osu!.exe", "osu!.exe", None)
            .unwrap();
        assert_eq!(first.state, ProgramState::Unrecognized);
        // Une détection plus tardive ne réécrit pas l'état connu.
        let again = store
            .find_or_create_program("c:/osu!/osu!.exe", "osu!.exe", Some(game))
            .unwrap();
        assert_eq!(again, first);

        let as_game = store
            .find_or_create_program("steam:1145360", "Hades.exe", Some(game))
            .unwrap();
        assert_eq!(as_game.state, ProgramState::Game);
        assert_eq!(as_game.game_id, Some(game));
    }

    #[test]
    fn session_lifecycle() {
        let (_dir, mut store) = store();
        let game = store
            .game_for_source(SourceKind::Catalog, "hades", "Hades", 0)
            .unwrap();
        let program = store
            .find_or_create_program("steam:1145360", "Hades.exe", Some(game))
            .unwrap();
        let id = store.open_session(&new_session(program.id, 1_000)).unwrap();

        store
            .checkpoint_session(id, &progress(61_000, 50_000, 60_000))
            .unwrap();
        store
            .close_session(id, &progress(91_000, 70_000, 90_000))
            .unwrap();
        let row: (i64, i64, i64, bool, Option<i64>) = store
            .connection()
            .query_row(
                "SELECT ended_at, active_ms, launched_ms, is_open, origin_game_id FROM session WHERE id = ?1",
                [id.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(row, (91_000, 70_000, 90_000, false, Some(game.0)));

        // Une session close ne bouge plus.
        let err = store
            .checkpoint_session(id, &progress(120_000, 0, 0))
            .unwrap_err();
        assert!(matches!(err, Error::SessionNotOpen(s) if s == id));
    }

    #[test]
    fn wall_clock_stepping_back_keeps_measured_durations() {
        let (_dir, store) = store();
        let program = store
            .find_or_create_program("/opt/x/x.bin", "x.bin", None)
            .unwrap();
        let id = store
            .open_session(&new_session(program.id, 3_600_000))
            .unwrap();
        // L'horloge murale a reculé d'une heure ; les durées, monotones, non.
        store
            .checkpoint_session(id, &progress(60_000, 90_000, 120_000))
            .unwrap();
        let row: (i64, i64, i64) = store
            .connection()
            .query_row(
                "SELECT ended_at, active_ms, launched_ms FROM session WHERE id = ?1",
                [id.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, (3_600_000, 90_000, 120_000));
    }

    #[test]
    fn unrecognized_session_has_no_origin_game() {
        let (_dir, store) = store();
        let program = store
            .find_or_create_program("/opt/x/x.bin", "x.bin", None)
            .unwrap();
        let id = store.open_session(&new_session(program.id, 0)).unwrap();
        let origin: Option<i64> = store
            .connection()
            .query_row(
                "SELECT origin_game_id FROM session WHERE id = ?1",
                [id.0],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(origin, None);
    }

    #[test]
    fn session_for_unknown_program_is_refused() {
        let (_dir, store) = store();
        let err = store
            .open_session(&new_session(ProgramId(42), 0))
            .unwrap_err();
        assert!(matches!(err, Error::UnknownProgram(ProgramId(42))));
    }

    #[test]
    fn open_sessions_are_closed_at_their_last_checkpoint() {
        let (_dir, store) = store();
        let program = store
            .find_or_create_program("/opt/x/x.bin", "x.bin", None)
            .unwrap();
        let open = store.open_session(&new_session(program.id, 0)).unwrap();
        store
            .checkpoint_session(open, &progress(60_000, 30_000, 60_000))
            .unwrap();
        let closed = store
            .open_session(&new_session(program.id, 100_000))
            .unwrap();
        store
            .close_session(closed, &progress(110_000, 1_000, 10_000))
            .unwrap();

        assert_eq!(store.close_open_sessions().unwrap(), 1);
        assert_eq!(store.close_open_sessions().unwrap(), 0);
        let (ended_at, is_open): (i64, bool) = store
            .connection()
            .query_row(
                "SELECT ended_at, is_open FROM session WHERE id = ?1",
                [open.0],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((ended_at, is_open), (60_000, false));
    }
}
