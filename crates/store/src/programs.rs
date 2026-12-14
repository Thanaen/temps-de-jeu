//! Les programmes non reconnus, pour leur écran (T064, FR-021) : ce que
//! l'agent a vu tourner sans savoir si c'est un jeu, et qui attend la
//! décision de l'utilisateur. Puis les programmes écartés (FR-024), dont
//! seul le nom est gardé.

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
    /// Le jour local de sa première session.
    pub first_seen: Date,
}

/// Un programme écarté : seul son nom est gardé, pour ne plus le proposer
/// et pour le lister (FR-024).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DismissedProgram {
    pub id: ProgramId,
    /// Le nom de l'exécutable, tel que l'agent l'affiche.
    pub name: String,
}

/// Les programmes non reconnus qui attendent une décision : ceux vus
/// tourner, par une session qui n'est pas en cours d'effacement. Un
/// programme écarté puis proposé de nouveau (FR-024) n'y revient qu'à son
/// prochain lancement. La liste et le compte de l'état en direct
/// (`live.rs`) partent de là : ils s'accordent toujours.
pub(crate) const PROPOSED_FROM: &str = "FROM program p
     JOIN session s ON s.program_id = p.id AND s.purge_after IS NULL
     WHERE p.state = 'unrecognized' AND p.purge_after IS NULL";

/// Les programmes écartés que « Proposer de nouveau » peut rendre : pendant
/// le délai d'annulation, c'est l'annulation qui sert, et l'agent refuse
/// `restore_dismissed` (`corrections.rs`). La purge les ajoute à l'échéance.
const DISMISSED: &str = "FROM program WHERE state = 'dismissed' AND purge_after IS NULL";

/// Un morceau de nom pour le tri : un caractère, sans majuscule, ou un
/// nombre, rangé par sa longueur puis ses chiffres, sans les zéros de tête.
/// Un nombre se range où se rangerait son premier chiffre.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Char(char),
    Number(usize, String),
}

impl Ord for Piece {
    fn cmp(&self, other: &Piece) -> std::cmp::Ordering {
        match (self, other) {
            (Piece::Char(a), Piece::Char(b)) => a.cmp(b),
            (Piece::Number(a, x), Piece::Number(b, y)) => (a, x).cmp(&(b, y)),
            (Piece::Char(a), Piece::Number(..)) => a.cmp(&'0'),
            (Piece::Number(..), Piece::Char(b)) => '0'.cmp(b),
        }
    }
}

impl PartialOrd for Piece {
    fn partial_cmp(&self, other: &Piece) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// La clé de tri d'un nom : sans tenir compte des majuscules, et ses
/// nombres dans l'ordre des nombres (« outil-9.exe » avant
/// « outil-10.exe »).
fn name_order(name: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::from(c);
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                digits.push(d);
            }
            let digits = digits.trim_start_matches('0').to_owned();
            pieces.push(Piece::Number(digits.len(), digits));
        } else {
            pieces.extend(c.to_lowercase().map(Piece::Char));
        }
    }
    pieces
}

impl ReadStore {
    /// Les programmes qui attendent une décision ([`PROPOSED_FROM`]), comme
    /// les compte l'état en direct (`unrecognized_pending`), du premier vu
    /// au dernier : une ligne ne change pas de place pendant que son temps
    /// avance. Une session en cours d'effacement n'est pas comptée.
    pub fn unrecognized_programs(&self) -> Result<Vec<UnrecognizedProgram>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT p.id, p.display_name, SUM(s.active_ms), COUNT(s.id),
                    MIN(s.local_date) AS first_seen
             {PROPOSED_FROM}
             GROUP BY p.id
             ORDER BY first_seen, p.id"
        ))?;
        let rows = statement.query_map([], |row| {
            Ok(UnrecognizedProgram {
                id: ProgramId(row.get(0)?),
                name: row.get(1)?,
                observed: millis(row.get(2)?),
                sightings: row.get(3)?,
                first_seen: date_column(row, 4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Les programmes écartés, par nom ([`name_order`]) : une ligne ne
    /// change pas de place quand une autre part.
    pub fn dismissed_programs(&self) -> Result<Vec<DismissedProgram>> {
        let mut statement = self
            .conn
            .prepare(&format!("SELECT id, display_name {DISMISSED}"))?;
        let rows = statement.query_map([], |row| {
            Ok(DismissedProgram {
                id: ProgramId(row.get(0)?),
                name: row.get(1)?,
            })
        })?;
        let mut programs: Vec<DismissedProgram> = rows.collect::<std::result::Result<_, _>>()?;
        programs.sort_by_cached_key(|program| (name_order(&program.name), program.id.0));
        Ok(programs)
    }

    /// Le nombre de [`ReadStore::dismissed_programs`], pour les Réglages.
    pub fn dismissed_count(&self) -> Result<u32> {
        Ok(self
            .conn
            .query_row(&format!("SELECT COUNT(*) {DISMISSED}"), [], |row| {
                row.get(0)
            })?)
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
    fn rows(history: &History) -> Vec<(String, u64, u32, Date)> {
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
                ("TerraNova.x86_64".into(), 200, 4, date(2026, 11, 28)),
                ("blender.exe".into(), 95, 2, date(2026, 12, 1)),
            ]
        );
    }

    /// Un programme sans session (proposé de nouveau, FR-024, et pas
    /// relancé depuis) n'attend rien : ni dans la liste, ni dans le compte.
    #[test]
    fn a_program_never_seen_running_is_not_proposed() {
        let history = history();
        unrecognized(&history, "a-quiet.exe");
        let seen = unrecognized(&history, "z-seen.exe");
        history.session(seen, "2026-12-04", SATURDAY - 24 * HOUR, 0, HOUR);
        assert_eq!(
            rows(&history),
            [("z-seen.exe".into(), 60, 1, date(2026, 12, 4))]
        );
        assert_eq!(history.store.unrecognized_pending().unwrap(), 1);
    }

    /// Toutes ses sessions en cours d'effacement : il sort de la liste et
    /// du compte ensemble.
    #[test]
    fn the_list_and_the_count_agree_when_sessions_are_deleted() {
        let history = history();
        let program = unrecognized(&history, "blender.exe");
        history.session(program, "2026-12-04", SATURDAY - 24 * HOUR, 0, HOUR);
        history.session(program, "2026-12-03", SATURDAY - 2 * 24 * HOUR, 0, HOUR);
        assert_eq!(history.store.unrecognized_pending().unwrap(), 1);
        history.sql(
            "UPDATE session SET purge_after = 9 WHERE program_id = ?1",
            [program.0],
        );
        assert_eq!(rows(&history), []);
        assert_eq!(history.store.unrecognized_pending().unwrap(), 0);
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
            [("kept.exe".into(), 60, 1, date(2026, 12, 4))]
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
            [("blender.exe".into(), 60, 1, date(2026, 12, 4))]
        );
    }
    fn dismissed(history: &History) -> Vec<String> {
        history
            .read
            .dismissed_programs()
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect()
    }

    /// Écarte `program` et laisse passer le délai d'annulation : la purge
    /// le réduit à son nom.
    fn dismiss_for_good(history: &mut History, program: ProgramId) {
        history
            .store
            .dismiss(
                NotGameTarget::Program {
                    program_id: program,
                },
                0,
            )
            .unwrap();
        history.store.purge_expired(i64::MAX).unwrap();
    }

    #[test]
    fn dismissed_programs_are_listed_by_name_whatever_the_case_and_numbers() {
        let mut history = history();
        for exe in [
            "zeta.exe",
            "outil-10.exe",
            "Obs64.exe",
            "outil-9.exe",
            "Alpha.exe",
            "alpha2.exe",
        ] {
            let program = unrecognized(&history, exe);
            history.session(program, "2026-12-04", SATURDAY - 24 * HOUR, 0, HOUR);
            dismiss_for_good(&mut history, program);
        }
        unrecognized(&history, "waiting.exe");
        assert_eq!(
            dismissed(&history),
            [
                "Alpha.exe",
                "alpha2.exe",
                "Obs64.exe",
                "outil-9.exe",
                "outil-10.exe",
                "zeta.exe",
            ]
        );
        assert_eq!(history.read.dismissed_count().unwrap(), 6);
    }

    /// Pendant le délai d'annulation, l'écart se défait encore : il n'est
    /// pas dans la liste, ni dans le compte.
    #[test]
    fn a_dismissal_still_in_its_delay_is_left_out() {
        let mut history = history();
        let program = unrecognized(&history, "blender.exe");
        history
            .store
            .dismiss(
                NotGameTarget::Program {
                    program_id: program,
                },
                0,
            )
            .unwrap();
        assert_eq!(dismissed(&history), Vec::<String>::new());
        assert_eq!(history.read.dismissed_count().unwrap(), 0);
        history.store.purge_expired(i64::MAX).unwrap();
        assert_eq!(dismissed(&history), ["blender.exe"]);
        assert_eq!(history.read.dismissed_count().unwrap(), 1);
    }

    /// « Proposer de nouveau » retire le programme de la liste.
    #[test]
    fn a_restored_program_leaves_the_list() {
        let mut history = history();
        let kept = unrecognized(&history, "kept.exe");
        let restored = unrecognized(&history, "restored.exe");
        dismiss_for_good(&mut history, kept);
        dismiss_for_good(&mut history, restored);
        history.store.restore_dismissed(restored).unwrap();
        assert_eq!(dismissed(&history), ["kept.exe"]);
        assert_eq!(history.read.dismissed_programs().unwrap()[0].id, kept);
        assert_eq!(history.read.dismissed_count().unwrap(), 1);
    }
}
