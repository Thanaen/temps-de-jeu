//! Purge des effacements dont le délai d'annulation est passé (T011,
//! data-model.md « Opérations et leurs effets »).
//!
//! Appelée à l'échéance et au démarrage de l'agent, pour les échéances
//! passées pendant qu'il était arrêté. Tout se fait dans une transaction :
//! un arrêt au milieu laisse la base comme avant.

use rusqlite::params;

use crate::{Result, Store};

/// Ce qu'une purge a retiré.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeReport {
    pub sessions: usize,
    pub games: usize,
    pub programs_deleted: usize,
    /// Programmes écartés réduits à leur nom (FR-042).
    pub programs_reduced: usize,
}

impl PurgeReport {
    pub fn is_empty(&self) -> bool {
        *self == PurgeReport::default()
    }
}

/// Jeux dont l'échéance est passée.
const EXPIRED_GAMES: &str = "SELECT id FROM game WHERE purge_after <= ?1";

impl Store {
    /// Applique toutes les échéances passées à `now_ms` :
    ///
    /// - une session échue est supprimée ;
    /// - un programme écarté échu, ou dont le jeu est supprimé, est réduit à
    ///   son identité et son nom, et ses sessions sont supprimées ;
    /// - un autre programme échu, ou dont le jeu est supprimé, est supprimé
    ///   avec ses sessions ; il sera de nouveau détecté s'il tourne ;
    /// - un jeu échu est supprimé avec ses sources, son temps antérieur, ses
    ///   métadonnées et les sessions qui le prenaient pour origine ; un jeu
    ///   fusionné dans celui-ci redevient indépendant ;
    /// - un jeu dont les programmes viennent tous d'être écartés (« Ce n'est
    ///   pas un jeu », FR-020) est supprimé de la même façon, sans échéance
    ///   propre.
    pub fn purge_expired(&mut self, now_ms: i64) -> Result<PurgeReport> {
        let tx = self.conn.transaction()?;
        let sessions = tx.execute(
            &format!(
                "DELETE FROM session
                 WHERE purge_after <= ?1
                    OR origin_game_id IN ({EXPIRED_GAMES})
                    OR program_id IN (
                        SELECT id FROM program
                        WHERE purge_after <= ?1
                           OR (state <> 'dismissed' AND game_id IN ({EXPIRED_GAMES})))"
            ),
            params![now_ms],
        )?;
        // Jeux dont tous les programmes vont être écartés (FR-020) : ils
        // n'ont pas d'échéance propre et disparaissent s'ils restent vides.
        let emptied: Vec<i64> = tx
            .prepare(&format!(
                "SELECT DISTINCT game_id FROM program
                 WHERE state = 'dismissed' AND game_id IS NOT NULL
                   AND (purge_after <= ?1 OR game_id IN ({EXPIRED_GAMES}))"
            ))?
            .query_map(params![now_ms], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let programs_reduced = tx.execute(
            &format!(
                "UPDATE program SET game_id = NULL, purge_after = NULL
                 WHERE state = 'dismissed'
                   AND (purge_after <= ?1 OR game_id IN ({EXPIRED_GAMES}))"
            ),
            params![now_ms],
        )?;
        let programs_deleted = tx.execute(
            &format!(
                "DELETE FROM program
                 WHERE state <> 'dismissed'
                   AND (purge_after <= ?1 OR game_id IN ({EXPIRED_GAMES}))"
            ),
            params![now_ms],
        )?;
        let mut games = tx.execute("DELETE FROM game WHERE purge_after <= ?1", params![now_ms])?;
        for game in emptied {
            games += tx.execute(
                "DELETE FROM game WHERE id = ?1
                   AND NOT EXISTS (SELECT 1 FROM program WHERE game_id = ?1)
                   AND NOT EXISTS (SELECT 1 FROM session WHERE origin_game_id = ?1)",
                params![game],
            )?;
        }
        tx.commit()?;
        Ok(PurgeReport {
            sessions,
            games,
            programs_deleted,
            programs_reduced,
        })
    }

    /// Oublie les programmes non reconnus que personne n'a tranchés et que
    /// `excluded` écarte d'office : ce que les listes embarquées d'une
    /// version plus récente excluent (l'écran de verrouillage de Windows,
    /// #109). Le programme et ses sessions sont supprimés, comme s'il avait
    /// été exclu dès le départ (FR-042). `excluded` reçoit l'identité du
    /// programme, son chemin. Rend le nombre de programmes oubliés.
    pub fn forget_excluded(&mut self, excluded: impl Fn(&str) -> bool) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let candidates: Vec<(i64, String)> = tx
            .prepare(
                "SELECT id, identity FROM program
                 WHERE state = 'unrecognized' AND decided_by_user = 0",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let forgotten: Vec<i64> = candidates
            .into_iter()
            .filter(|(_, identity)| excluded(identity))
            .map(|(id, _)| id)
            .collect();
        for id in &forgotten {
            tx.execute("DELETE FROM session WHERE program_id = ?1", [id])?;
            tx.execute("DELETE FROM program WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(forgotten.len())
    }
}

#[cfg(test)]
mod tests {
    use tdj_core::identity::Title;
    use tdj_core::model::{Detection, Precision, SourceKind};
    use tdj_core::undo::purge_deadline;

    use super::*;
    use crate::{GameId, NewSession, ProgramId, SessionId};

    struct Fixture {
        _dir: tempfile::TempDir,
        store: Store,
    }

    impl Fixture {
        fn new() -> Fixture {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("t.db")).unwrap();
            Fixture { _dir: dir, store }
        }

        fn game(&mut self, name: &str) -> GameId {
            self.store
                .game_for_title(
                    &Title {
                        name: name.into(),
                        source: SourceKind::Catalog,
                        external_id: name.into(),
                    },
                    0,
                )
                .unwrap()
        }

        fn program(&self, identity: &str, game: Option<GameId>) -> ProgramId {
            self.store
                .find_or_create_program(identity, identity, game)
                .unwrap()
                .id
        }

        fn session(&self, program_id: ProgramId) -> SessionId {
            self.store
                .open_session(&NewSession {
                    program_id,
                    started_at_ms: 0,
                    local_date: "2026-12-07",
                    utc_offset_min: 60,
                    detection: Detection::Catalog,
                    precision: Precision::Full,
                })
                .unwrap()
        }

        fn sql(&self, sql: &str) {
            self.store.connection().execute_batch(sql).unwrap();
        }

        fn count(&self, sql: &str) -> i64 {
            self.store
                .connection()
                .query_row(sql, [], |r| r.get(0))
                .unwrap()
        }
    }

    const REQUESTED: i64 = 1_000_000;

    #[test]
    fn excluded_unrecognized_programs_are_forgotten_with_their_sessions() {
        let mut f = Fixture::new();
        let game = f.game("hades");
        let lock = f.program("c:/windows/lockapp.exe", None);
        f.session(lock);
        f.session(lock);
        let kept = f.program("c:/games/trap.exe", None);
        f.session(kept);
        // Ce que l'utilisateur a tranché, ou un jeu, ne bouge pas.
        let decided = f.program("c:/windows/decided.exe", None);
        f.sql(&format!(
            "UPDATE program SET decided_by_user = 1 WHERE id = {}",
            decided.0
        ));
        let played = f.program("c:/windows/played.exe", Some(game));
        f.session(played);
        let excluded = |identity: &str| identity.starts_with("c:/windows/");

        assert_eq!(f.store.forget_excluded(excluded).unwrap(), 1);
        assert_eq!(f.count("SELECT COUNT(*) FROM session"), 2);
        assert_eq!(
            f.count(&format!(
                "SELECT COUNT(*) FROM program WHERE id = {}",
                lock.0
            )),
            0
        );
        assert_eq!(f.count("SELECT COUNT(*) FROM program"), 3);
        // Une seconde fois, rien de plus.
        assert_eq!(f.store.forget_excluded(excluded).unwrap(), 0);
    }

    #[test]
    fn nothing_expires_before_the_undo_delay() {
        let mut f = Fixture::new();
        let game = f.game("hades");
        let program = f.program("hades.exe", Some(game));
        f.session(program);
        let deadline = purge_deadline(REQUESTED);
        f.sql(&format!("UPDATE session SET purge_after = {deadline}"));

        let report = f.store.purge_expired(deadline - 1).unwrap();
        assert!(report.is_empty());
        assert_eq!(f.count("SELECT COUNT(*) FROM session"), 1);

        let report = f.store.purge_expired(deadline).unwrap();
        assert_eq!(report.sessions, 1);
        assert_eq!(f.count("SELECT COUNT(*) FROM session"), 0);
        // La suppression d'une session ne touche ni le jeu ni le programme.
        assert_eq!(f.count("SELECT COUNT(*) FROM program"), 1);
        assert_eq!(f.count("SELECT COUNT(*) FROM game"), 1);
    }

    #[test]
    fn deleted_game_takes_everything_with_it() {
        let mut f = Fixture::new();
        let game = f.game("hades");
        let other = f.game("celeste");
        let merged = f.game("hades-epic");
        let program = f.program("hades.exe", Some(game));
        f.session(program);
        f.session(program);
        let kept = f.program("celeste.exe", Some(other));
        f.session(kept);
        f.sql(&format!(
            "UPDATE game SET merged_into = {g} WHERE id = {m};
             INSERT INTO prior_time VALUES ({g}, 'steam', 3600000, 0);
             INSERT INTO game_metadata VALUES ({g}, 'Hades', NULL, 'fetched', 0);
             UPDATE game SET purge_after = 10 WHERE id = {g};
             UPDATE program SET purge_after = 10 WHERE game_id = {g};
             UPDATE session SET purge_after = 10 WHERE program_id = {p};",
            g = game.0,
            m = merged.0,
            p = program.0,
        ));

        let report = f.store.purge_expired(10).unwrap();
        assert_eq!(
            report,
            PurgeReport {
                sessions: 2,
                games: 1,
                programs_deleted: 1,
                programs_reduced: 0
            }
        );
        for table in ["game_source", "prior_time", "game_metadata"] {
            let n = f.count(&format!(
                "SELECT COUNT(*) FROM {table} WHERE game_id = {}",
                game.0
            ));
            assert_eq!(n, 0, "{table}");
        }
        assert_eq!(f.count("SELECT COUNT(*) FROM session"), 1);
        let merged_into: Option<i64> = f
            .store
            .connection()
            .query_row(
                "SELECT merged_into FROM game WHERE id = ?1",
                [merged.0],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(merged_into, None, "le jeu fusionné redevient indépendant");
    }

    #[test]
    fn dismissed_game_leaves_only_program_names() {
        // « Ce n'est pas un jeu » (FR-020) : programmes écartés, jeu supprimé.
        let mut f = Fixture::new();
        let game = f.game("discord");
        let program = f.program("discord.exe", Some(game));
        f.session(program);
        f.sql(&format!(
            "UPDATE program SET state = 'dismissed', decided_by_user = 1, purge_after = 10
               WHERE id = {p};
             UPDATE session SET purge_after = 10;",
            p = program.0,
        ));

        let report = f.store.purge_expired(10).unwrap();
        assert_eq!(
            report,
            PurgeReport {
                sessions: 1,
                games: 1,
                programs_deleted: 0,
                programs_reduced: 1
            }
        );
        let (state, game_id, purge_after): (String, Option<i64>, Option<i64>) = f
            .store
            .connection()
            .query_row("SELECT state, game_id, purge_after FROM program", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(
            (state.as_str(), game_id, purge_after),
            ("dismissed", None, None)
        );
    }

    #[test]
    fn game_with_a_remaining_program_survives_a_dismissal() {
        let mut f = Fixture::new();
        let game = f.game("hades");
        let dismissed = f.program("hades-launcher.exe", Some(game));
        f.program("hades.exe", Some(game));
        f.sql(&format!(
            "UPDATE program SET state = 'dismissed', purge_after = 10 WHERE id = {}",
            dismissed.0
        ));
        let report = f.store.purge_expired(10).unwrap();
        assert_eq!(report.games, 0);
        assert_eq!(report.programs_reduced, 1);
        assert_eq!(f.count("SELECT COUNT(*) FROM game"), 1);
    }

    #[test]
    fn undo_clears_the_deadline() {
        let mut f = Fixture::new();
        let program = f.program("x.bin", None);
        f.session(program);
        f.sql("UPDATE session SET purge_after = 10; UPDATE session SET purge_after = NULL;");
        assert!(f.store.purge_expired(i64::MAX).unwrap().is_empty());
        assert_eq!(f.count("SELECT COUNT(*) FROM session"), 1);
    }

    #[test]
    fn agent_start_closes_sessions_and_purges() {
        let mut f = Fixture::new();
        let program = f.program("x.bin", None);
        f.session(program);
        let doomed = f.session(program);
        f.sql(&format!(
            "UPDATE session SET purge_after = 10 WHERE id = {}",
            doomed.0
        ));

        let (closed, purged) = f.store.on_agent_start(20).unwrap();
        assert_eq!(closed, 2);
        assert_eq!(purged.sessions, 1);
        assert_eq!(f.count("SELECT COUNT(*) FROM session WHERE is_open = 1"), 0);
    }
}
