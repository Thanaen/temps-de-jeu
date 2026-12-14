//! Les programmes non reconnus, pour leur écran (T064, FR-021) : ce que
//! l'agent a vu tourner sans savoir si c'est un jeu, et qui attend la
//! décision de l'utilisateur.

use std::time::Duration;

use jiff::civil::Date;
use rusqlite::OptionalExtension as _;
use tdj_core::model::{ProgramId, ProgramState};

use crate::stats::{date_column, millis};
use crate::{ReadStore, Result};

/// Un programme non reconnu et ce que l'agent en a observé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnrecognizedProgram {
    pub id: ProgramId,
    /// Le nom de l'exécutable, tel que l'agent l'affiche.
    pub name: String,
    /// Temps actif de ses sessions : ce que « C'est un jeu » ajoute aux
    /// statistiques.
    pub observed: Duration,
    /// Nombre de fois où il a été vu tourner : ses sessions.
    pub sightings: u32,
    /// Le jour local de sa première session ; `None` s'il n'en a aucune.
    pub first_seen: Option<Date>,
}

impl ReadStore {
    /// Les programmes qui attendent une décision, comme les compte
    /// l'état en direct (`unrecognized_pending`), du premier vu au dernier :
    /// une ligne ne change pas de place pendant que son temps avance. Une
    /// session en cours d'effacement n'est pas comptée.
    pub fn unrecognized_programs(&self) -> Result<Vec<UnrecognizedProgram>> {
        let mut statement = self.conn.prepare(
            "SELECT p.id, p.display_name, COALESCE(SUM(s.active_ms), 0), COUNT(s.id),
                    MIN(s.local_date) AS first_seen
             FROM program p
             LEFT JOIN session s ON s.program_id = p.id AND s.purge_after IS NULL
             WHERE p.state = 'unrecognized' AND p.purge_after IS NULL
             GROUP BY p.id
             ORDER BY first_seen IS NULL, first_seen, p.id",
        )?;
        let rows = statement.query_map([], |row| {
            let first_seen: Option<String> = row.get(4)?;
            Ok(UnrecognizedProgram {
                id: ProgramId(row.get(0)?),
                name: row.get(1)?,
                observed: millis(row.get(2)?),
                sightings: row.get(3)?,
                first_seen: first_seen.map(|_| date_column(row, 4)).transpose()?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Ce que la base retient d'un programme : jeu, non reconnu ou écarté ;
    /// `None` s'il n'y est plus.
    pub fn program_state(&self, program: ProgramId) -> Result<Option<ProgramState>> {
        let state: Option<String> = self
            .conn
            .query_row(
                "SELECT state FROM program WHERE id = ?1",
                [program.0],
                |row| row.get(0),
            )
            .optional()?;
        Ok(state.map(|state| {
            ProgramState::parse(&state).expect("program.state contraint par le schéma")
        }))
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use tdj_core::protocol::NotGameTarget;

    use super::*;
    use crate::test_history::*;

    /// Ce que l'écran montre d'un programme : nom, minutes observées, fois
    /// où il a été vu, premier jour.
    fn rows(history: &History) -> Vec<(String, u64, u32, Option<Date>)> {
        history
            .read
            .unrecognized_programs()
            .unwrap()
            .into_iter()
            .map(|p| (p.name, p.observed.as_secs() / 60, p.sightings, p.first_seen))
            .collect()
    }

    fn unrecognized(history: &History, exe: &str) -> ProgramId {
        history
            .store
            .find_or_create_program(&format!("/jeux/{exe}"), exe, None)
            .unwrap()
            .id
    }

    #[test]
    fn unrecognized_programs_are_listed_with_what_was_observed() {
        let history = history();
        let blender = unrecognized(&history, "blender.exe");
        let terra = unrecognized(&history, "TerraNova.x86_64");
        history.session(blender, "2026-12-01", SATURDAY - 4 * 24 * HOUR, 0, HOUR);
        history.session(
            blender,
            "2026-12-03",
            SATURDAY - 2 * 24 * HOUR,
            0,
            35 * 60_000,
        );
        for (day, at) in [("2026-11-28", 7), ("2026-11-30", 5), ("2026-12-02", 3)] {
            history.session(terra, day, SATURDAY - at * 24 * HOUR, 0, 50 * 60_000);
        }
        history.session(terra, "2026-12-04", SATURDAY - 24 * HOUR, 0, 50 * 60_000);
        // Les jeux suivis n'y sont pas.
        assert_eq!(
            rows(&history),
            [
                ("TerraNova.x86_64".into(), 200, 4, Some(date(2026, 11, 28))),
                ("blender.exe".into(), 95, 2, Some(date(2026, 12, 1))),
            ]
        );
    }

    #[test]
    fn a_program_never_seen_running_comes_last_with_nothing_observed() {
        let history = history();
        let quiet = unrecognized(&history, "a-quiet.exe");
        let seen = unrecognized(&history, "z-seen.exe");
        history.session(seen, "2026-12-04", SATURDAY - 24 * HOUR, 0, HOUR);
        assert_eq!(
            rows(&history),
            [
                ("z-seen.exe".into(), 60, 1, Some(date(2026, 12, 4))),
                ("a-quiet.exe".into(), 0, 0, None),
            ]
        );
        assert_eq!(history.read.unrecognized_programs().unwrap()[1].id, quiet);
    }

    #[test]
    fn decided_programs_and_deleted_sessions_are_left_out() {
        let mut history = history();
        let kept = unrecognized(&history, "kept.exe");
        let game = unrecognized(&history, "game.exe");
        let dismissed = unrecognized(&history, "dismissed.exe");
        for program in [kept, game, dismissed] {
            history.session(program, "2026-12-04", SATURDAY - 24 * HOUR, 0, HOUR);
        }
        history.session(kept, "2026-12-03", SATURDAY - 2 * 24 * HOUR, 0, HOUR);
        history.sql(
            "UPDATE session SET purge_after = 9 WHERE program_id = ?1 AND local_date = '2026-12-03'",
            [kept.0],
        );
        history.store.mark_game(game, None, 0).unwrap();
        history
            .store
            .dismiss(
                NotGameTarget::Program {
                    program_id: dismissed,
                },
                0,
            )
            .unwrap();
        assert_eq!(
            rows(&history),
            [("kept.exe".into(), 60, 1, Some(date(2026, 12, 4)))]
        );
    }

    #[test]
    fn the_state_of_a_program_is_what_was_decided() {
        let mut history = history();
        let game = unrecognized(&history, "game.exe");
        let dismissed = unrecognized(&history, "dismissed.exe");
        let waiting = unrecognized(&history, "waiting.exe");
        history.store.mark_game(game, None, 0).unwrap();
        history
            .store
            .dismiss(
                NotGameTarget::Program {
                    program_id: dismissed,
                },
                0,
            )
            .unwrap();
        let state = |program| history.read.program_state(program).unwrap();
        assert_eq!(state(game), Some(ProgramState::Game));
        assert_eq!(state(dismissed), Some(ProgramState::Dismissed));
        assert_eq!(state(waiting), Some(ProgramState::Unrecognized));
        assert_eq!(state(ProgramId(999)), None);
    }

    /// Annulé, l'écart rend le programme à la liste, avec son temps.
    #[test]
    fn an_undone_dismissal_brings_the_program_back() {
        let mut history = history();
        let program = unrecognized(&history, "blender.exe");
        history.session(program, "2026-12-04", SATURDAY - 24 * HOUR, 0, HOUR);
        let dismissal = history
            .store
            .dismiss(
                NotGameTarget::Program {
                    program_id: program,
                },
                0,
            )
            .unwrap();
        assert_eq!(rows(&history), []);
        assert!(history.store.undo_dismissal(&dismissal).unwrap());
        assert_eq!(
            rows(&history),
            [("blender.exe".into(), 60, 1, Some(date(2026, 12, 4)))]
        );
    }
}
