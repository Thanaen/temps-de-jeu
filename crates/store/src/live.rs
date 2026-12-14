//! Ce que l'agent lit pour l'état en direct (contracts/ipc.md) : total du
//! jour, programmes à trier, nom du jeu en cours.

use rusqlite::OptionalExtension;
use tdj_core::model::GameId;

use crate::counted::{COUNTED_FROM, GAME_NAME};
use crate::programs::PROPOSED_FROM;
use crate::{Result, Store};

/// Un jeu tel que les stats le comptent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameName {
    /// Le jeu où il a été fusionné, s'il l'a été ; sinon lui-même.
    pub id: GameId,
    pub name: String,
}

impl Store {
    /// Temps actif écrit des sessions d'une date locale, tel que les stats le
    /// comptent : ni la session, ni son jeu, ni le jeu où il a été fusionné
    /// ne sont en cours d'effacement. Une session non reconnue n'a pas de jeu
    /// d'origine : elle n'y est pas.
    pub fn today_active_ms(&self, local_date: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            &format!("SELECT COALESCE(SUM(s.active_ms), 0) {COUNTED_FROM} AND s.local_date = ?1"),
            [local_date],
            |row| row.get(0),
        )?)
    }

    /// Programmes non reconnus qui attendent la décision de l'utilisateur :
    /// ceux que leur écran liste (`unrecognized_programs`).
    pub fn unrecognized_pending(&self) -> Result<u32> {
        Ok(self.conn.query_row(
            &format!("SELECT COUNT(DISTINCT p.id) {PROPOSED_FROM}"),
            [],
            |row| row.get(0),
        )?)
    }

    /// Jeu pour les stats (la cible d'une fusion, s'il y en a une) et nom
    /// affiché : celui de l'utilisateur, sinon le nom officiel, sinon le nom
    /// détecté. `None` si le jeu n'existe plus ou attend sa suppression
    /// (FR-026) : il n'est plus le jeu en cours.
    pub fn game_name(&self, game: GameId) -> Result<Option<GameName>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT t.id, {GAME_NAME}
                     FROM game g
                     JOIN game t ON t.id = COALESCE(g.merged_into, g.id)
                     LEFT JOIN game_metadata md ON md.game_id = t.id
                     WHERE g.id = ?1 AND g.purge_after IS NULL AND t.purge_after IS NULL"
                ),
                [game.0],
                |row| {
                    Ok(GameName {
                        id: GameId(row.get(0)?),
                        name: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// Jeu pour les stats de `game` : la cible de sa fusion, sinon lui-même,
    /// qu'il attende sa suppression ou non (le regroupement des sessions
    /// en cours ne change pas pendant le délai d'annulation). `None` si le
    /// jeu n'existe plus.
    pub fn stats_game(&self, game: GameId) -> Result<Option<GameId>> {
        Ok(self
            .conn
            .query_row(
                "SELECT COALESCE(merged_into, id) FROM game WHERE id = ?1",
                [game.0],
                |row| Ok(GameId(row.get(0)?)),
            )
            .optional()?)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use tdj_core::identity::Title;
    use tdj_core::model::{Detection, Launcher, Precision, ProgramId, SourceKind};

    use super::*;
    use crate::NewSession;

    const STEAM: SourceKind = SourceKind::Launcher(Launcher::Steam);

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        (dir, store)
    }

    fn title(name: &str, source: SourceKind, id: &str) -> Title {
        Title {
            name: name.into(),
            source,
            external_id: id.into(),
        }
    }

    fn session(store: &Store, program: ProgramId, date: &str, active_ms: i64) {
        let id = store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms: 0,
                local_date: date,
                utc_offset_min: 0,
                detection: Detection::Catalog,
                precision: Precision::Full,
            })
            .unwrap();
        store
            .connection()
            .execute(
                "UPDATE session SET active_ms = ?2, launched_ms = ?2 WHERE id = ?1",
                params![id.0, active_ms],
            )
            .unwrap();
    }

    #[test]
    fn today_counts_what_the_stats_count() {
        let (_dir, mut store) = store();
        let hades = store
            .game_for_title(&title("Hades", STEAM, "1"), 0)
            .unwrap();
        let other = store
            .game_for_title(&title("Celeste", STEAM, "2"), 0)
            .unwrap();
        let gone = store.game_for_title(&title("Gone", STEAM, "3"), 0).unwrap();
        let prog = |identity: &str, game: Option<GameId>| {
            store
                .find_or_create_program(identity, identity, game)
                .unwrap()
                .id
        };
        let (a, b, c, unknown) = (
            prog("a", Some(hades)),
            prog("b", Some(other)),
            prog("c", Some(gone)),
            prog("u", None),
        );
        session(&store, a, "2026-12-07", 1_000);
        session(&store, a, "2026-12-06", 50_000);
        session(&store, b, "2026-12-07", 200);
        session(&store, c, "2026-12-07", 7_000);
        session(&store, unknown, "2026-12-07", 9_000);
        let deleted = {
            session(&store, a, "2026-12-07", 40);
            store.connection().last_insert_rowid()
        };
        store
            .connection()
            .execute(
                "UPDATE session SET purge_after = 9 WHERE id = ?1",
                [deleted],
            )
            .unwrap();
        store
            .connection()
            .execute("UPDATE game SET purge_after = 9 WHERE id = ?1", [gone.0])
            .unwrap();
        assert_eq!(store.today_active_ms("2026-12-07").unwrap(), 1_200);
        assert_eq!(store.today_active_ms("2026-12-01").unwrap(), 0);

        // Fusionné dans un jeu en cours d'effacement : plus compté.
        store
            .connection()
            .execute(
                "UPDATE game SET merged_into = ?2 WHERE id = ?1",
                [other.0, gone.0],
            )
            .unwrap();
        assert_eq!(store.today_active_ms("2026-12-07").unwrap(), 1_000);
    }

    #[test]
    fn unrecognized_programs_are_counted_until_decided() {
        let (_dir, store) = store();
        assert_eq!(store.unrecognized_pending().unwrap(), 0);
        for identity in ["/a", "/b", "/c"] {
            let program = store
                .find_or_create_program(identity, identity, None)
                .unwrap();
            session(&store, program.id, "2026-12-07", 1_000);
            session(&store, program.id, "2026-12-08", 1_000);
        }
        // Pas encore vu tourner : rien n'attend de décision.
        store.find_or_create_program("/d", "d", None).unwrap();
        store
            .connection()
            .execute(
                "UPDATE program SET purge_after = 9 WHERE identity = '/b'",
                [],
            )
            .unwrap();
        store
            .connection()
            .execute(
                "UPDATE program SET state = 'dismissed' WHERE identity = '/c'",
                [],
            )
            .unwrap();
        assert_eq!(store.unrecognized_pending().unwrap(), 1);
    }

    #[test]
    fn game_name_prefers_the_user_then_the_official_name() {
        let (_dir, mut store) = store();
        let hades = store
            .game_for_title(&title("hades.exe", STEAM, "1"), 0)
            .unwrap();
        let target = store
            .game_for_title(&title("Celeste", STEAM, "2"), 0)
            .unwrap();
        let name = |store: &Store, id| store.game_name(id).unwrap();
        assert_eq!(
            name(&store, hades),
            Some(GameName {
                id: hades,
                name: "hades.exe".into()
            })
        );

        store
            .connection()
            .execute(
                "INSERT INTO game_metadata (game_id, official_name, status, last_attempt_at)
                 VALUES (?1, 'Hades', 'fetched', 0)",
                [hades.0],
            )
            .unwrap();
        assert_eq!(
            name(&store, hades),
            Some(GameName {
                id: hades,
                name: "Hades".into()
            })
        );

        store
            .connection()
            .execute(
                "UPDATE game SET custom_name = 'Mon Hades' WHERE id = ?1",
                [hades.0],
            )
            .unwrap();
        assert_eq!(
            name(&store, hades),
            Some(GameName {
                id: hades,
                name: "Mon Hades".into()
            })
        );

        // Fusionné : le nom et l'identifiant sont ceux de la cible.
        store
            .connection()
            .execute(
                "UPDATE game SET merged_into = ?2 WHERE id = ?1",
                [hades.0, target.0],
            )
            .unwrap();
        assert_eq!(
            name(&store, hades),
            Some(GameName {
                id: target,
                name: "Celeste".into()
            })
        );
        assert_eq!(name(&store, GameId(999)), None);
    }
}
