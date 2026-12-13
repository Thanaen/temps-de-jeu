use tdj_core::identity::Title;
use tdj_core::model::SourceKind;

use super::*;
use crate::GameId;

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
}

/// Une session close : (programme, début, fin, temps actif, journée).
type Session = (&'static str, i64, i64, i64, &'static str);

/// (programme, début, fin, temps actif, temps lancé, précision, journée)
type Stored = (String, i64, i64, i64, i64, String, String);

const MIN: i64 = 60_000;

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

    fn sessions(&mut self, game: GameId, sessions: &[Session]) {
        for (exe, start, end, active, day) in sessions {
            let identity = format!("{}/{exe}", game.0);
            let program = self
                .store
                .find_or_create_program(&identity, exe, Some(game))
                .unwrap()
                .id;
            self.store
                .connection()
                .execute(
                    "INSERT INTO session (program_id, origin_game_id, started_at, ended_at,
                         local_date, utc_offset_min, active_ms, launched_ms, detection,
                         precision, is_open)
                     VALUES (?1, ?2, ?3, ?4, ?5, 60, ?6, ?4 - ?3, 'catalog', 'full', 0)",
                    params![program.0, game.0, start, end, day, active],
                )
                .unwrap();
        }
    }

    fn stored(&self) -> Vec<Stored> {
        self.store
            .connection()
            .prepare(
                "SELECT p.display_name, s.started_at, s.ended_at, s.active_ms, s.launched_ms,
                        s.precision, s.local_date
                 FROM session s JOIN program p ON p.id = s.program_id
                 ORDER BY s.origin_game_id, s.started_at",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }
}

fn row(exe: &str, start: i64, end: i64, active: i64, day: &str) -> Stored {
    (
        exe.into(),
        start,
        end,
        active,
        end - start,
        "full".into(),
        day.into(),
    )
}

/// L'historique d'avant « une seule session par jeu » : lanceur, client,
/// gestionnaire de plantage et module du moteur, chacun sa session.
#[test]
fn the_executables_of_one_game_become_one_session() {
    let mut f = Fixture::new();
    let game = f.game("Lumen");
    f.sessions(
        game,
        &[
            ("launcher", 0, MIN, 0, "2026-12-11"),
            ("client", MIN / 10, 120 * MIN, 110 * MIN, "2026-12-11"),
            ("crashpad_handler", MIN, 120 * MIN, 0, "2026-12-11"),
            ("runtime", 119 * MIN, 120 * MIN - 1, MIN / 4, "2026-12-11"),
        ],
    );

    assert_eq!(f.store.merge_overlapping_sessions(0).unwrap(), 3);
    assert_eq!(
        f.stored(),
        [row(
            "client",
            0,
            120 * MIN,
            110 * MIN + MIN / 4,
            "2026-12-11"
        )]
    );
}

#[test]
fn sessions_that_only_follow_each_other_or_belong_to_other_games_stay_apart() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    let trap = f.game("Trap");
    f.sessions(
        lumen,
        &[
            ("lumen", 0, 10 * MIN, 5 * MIN, "2026-12-11"),
            // Relance juste à la fin : c'est une micro-coupure, pas un doublon.
            ("lumen", 10 * MIN, 20 * MIN, 5 * MIN, "2026-12-11"),
        ],
    );
    f.sessions(trap, &[("trap", 5 * MIN, 15 * MIN, 5 * MIN, "2026-12-11")]);
    let before = f.stored();

    assert_eq!(f.store.merge_overlapping_sessions(0).unwrap(), 0);
    assert_eq!(f.stored(), before);
}

#[test]
fn a_session_that_starts_before_midnight_keeps_its_day_and_worst_precision() {
    let mut f = Fixture::new();
    let game = f.game("Lumen");
    f.sessions(
        game,
        &[
            ("launcher", 0, 2 * MIN, 0, "2026-12-11"),
            ("client", MIN, 90 * MIN, 80 * MIN, "2026-12-12"),
        ],
    );
    f.store
        .connection()
        .execute_batch("UPDATE session SET precision = 'degraded' WHERE active_ms = 0")
        .unwrap();

    f.store.merge_overlapping_sessions(0).unwrap();
    let mut merged = row("client", 0, 90 * MIN, 80 * MIN, "2026-12-11");
    merged.5 = "degraded".into();
    assert_eq!(f.stored(), [merged]);
}

#[test]
fn the_cleanup_runs_once_and_leaves_pending_and_open_sessions_alone() {
    let mut f = Fixture::new();
    let game = f.game("Lumen");
    f.sessions(
        game,
        &[
            ("client", 0, 60 * MIN, 50 * MIN, "2026-12-11"),
            ("crashpad_handler", 0, 60 * MIN, 0, "2026-12-11"),
        ],
    );
    f.store
        .connection()
        .execute_batch("UPDATE session SET purge_after = 1 WHERE active_ms = 0")
        .unwrap();
    f.sessions(
        game,
        &[
            ("client", 100 * MIN, 160 * MIN, 50 * MIN, "2026-12-11"),
            ("crashpad_handler", 100 * MIN, 160 * MIN, 0, "2026-12-11"),
        ],
    );
    f.store
        .connection()
        .execute_batch(&format!(
            "UPDATE session SET is_open = 1 WHERE started_at = {} AND active_ms = 0",
            100 * MIN
        ))
        .unwrap();
    let before = f.stored();

    assert_eq!(f.store.merge_overlapping_sessions(0).unwrap(), 0);
    assert_eq!(f.stored(), before);

    // Une fois l'historique nettoyé, plus rien n'est relu.
    f.store
        .connection()
        .execute_batch("UPDATE session SET purge_after = NULL, is_open = 0")
        .unwrap();
    assert_eq!(f.store.merge_overlapping_sessions(1).unwrap(), 0);
    assert_eq!(f.stored().len(), 4);
}
