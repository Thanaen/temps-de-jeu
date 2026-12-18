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

fn row(exe: &str, start: i64, end: i64, active: i64, day: &str, precision: &str) -> Stored {
    (
        exe.into(),
        start,
        end,
        active,
        end - start,
        precision.into(),
        day.into(),
    )
}

impl Fixture {
    fn degrade(&self, exe: &str) {
        self.store
            .connection()
            .execute(
                "UPDATE session SET precision = 'degraded'
                 WHERE program_id IN (SELECT id FROM program WHERE display_name = ?1)",
                [exe],
            )
            .unwrap();
    }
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

    f.store.coalesce_sessions().unwrap();
    let merged = row(
        "client",
        0,
        120 * MIN,
        110 * MIN + MIN / 4,
        "2026-12-11",
        "full",
    );
    assert_eq!(f.stored(), std::slice::from_ref(&merged));
    // Un second passage ne change plus rien.
    f.store.coalesce_sessions().unwrap();
    assert_eq!(f.stored(), [merged]);
}

#[test]
fn sessions_two_minutes_apart_or_of_other_games_stay_apart() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    let trap = f.game("Trap");
    f.sessions(
        lumen,
        &[
            ("lumen", 0, 10 * MIN, 5 * MIN, "2026-12-11"),
            // Relance 2 minutes après la fin : une nouvelle session.
            ("lumen", 12 * MIN, 20 * MIN, 5 * MIN, "2026-12-11"),
        ],
    );
    f.sessions(trap, &[("trap", 5 * MIN, 15 * MIN, 5 * MIN, "2026-12-11")]);
    let before = f.stored();

    f.store.coalesce_sessions().unwrap();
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
    f.degrade("launcher");

    f.store.coalesce_sessions().unwrap();
    assert_eq!(
        f.stored(),
        [row(
            "client",
            0,
            90 * MIN,
            80 * MIN,
            "2026-12-11",
            "degraded"
        )]
    );
}

/// Premier plan inconnu : chaque programme du jeu a compté le même temps
/// comme actif. Le plus grand est gardé, sans les additionner.
#[test]
fn a_degraded_measure_keeps_the_largest_active_time() {
    let mut f = Fixture::new();
    let game = f.game("Lumen");
    f.sessions(
        game,
        &[
            ("client", 0, 120 * MIN, 110 * MIN, "2026-12-11"),
            ("crashpad_handler", MIN, 120 * MIN, 108 * MIN, "2026-12-11"),
        ],
    );
    f.degrade("client");
    f.degrade("crashpad_handler");

    f.store.coalesce_sessions().unwrap();
    assert_eq!(
        f.stored(),
        [row(
            "client",
            0,
            120 * MIN,
            110 * MIN,
            "2026-12-11",
            "degraded"
        )]
    );
}

#[test]
fn sessions_waiting_for_their_deletion_are_left_alone() {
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
    let before = f.stored();

    f.store.coalesce_sessions().unwrap();
    assert_eq!(f.stored(), before);
}

/// Le jeu se ferme et se relance aussitôt (mise à jour, plantage) : une
/// seule session, sans l'écart, ni lancé ni actif.
#[test]
fn a_relaunch_within_two_minutes_continues_the_session() {
    let mut f = Fixture::new();
    let game = f.game("Lumen");
    f.sessions(
        game,
        &[
            ("lumen", 0, 10 * MIN, 8 * MIN, "2026-12-11"),
            ("lumen", 10 * MIN + 30_000, 30 * MIN, 15 * MIN, "2026-12-11"),
            // Juste sous les 2 minutes après la fin de la précédente.
            ("lumen", 32 * MIN - 1, 40 * MIN, 6 * MIN, "2026-12-11"),
        ],
    );

    f.store.coalesce_sessions().unwrap();
    let merged = (
        "lumen".to_string(),
        0,
        40 * MIN,
        29 * MIN,
        10 * MIN + (20 * MIN - 30_000) + (8 * MIN + 1),
        "full".to_string(),
        "2026-12-11".to_string(),
    );
    assert_eq!(f.stored(), std::slice::from_ref(&merged));
    f.store.coalesce_sessions().unwrap();
    assert_eq!(f.stored(), [merged]);
}

/// Des doublons d'avant #93 puis une relance : chaque grappe compte ses
/// temps à sa façon, puis les grappes s'additionnent.
#[test]
fn duplicates_then_a_relaunch_count_each_part_once() {
    let mut f = Fixture::new();
    let game = f.game("Lumen");
    f.sessions(
        game,
        &[
            ("client", 0, 60 * MIN, 50 * MIN, "2026-12-11"),
            ("crashpad_handler", MIN, 60 * MIN, 48 * MIN, "2026-12-11"),
            ("client", 61 * MIN, 91 * MIN, 25 * MIN, "2026-12-11"),
        ],
    );
    f.degrade("crashpad_handler");

    f.store.coalesce_sessions().unwrap();
    assert_eq!(
        f.stored(),
        [(
            "client".to_string(),
            0,
            91 * MIN,
            50 * MIN + 25 * MIN,
            60 * MIN + 30 * MIN,
            "degraded".to_string(),
            "2026-12-11".to_string(),
        )]
    );
}

/// À la clôture d'une session, l'agent ne fusionne que son jeu.
#[test]
fn merging_after_a_close_touches_only_that_game() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    let trap = f.game("Trap");
    f.sessions(
        lumen,
        &[
            ("lumen", 0, 10 * MIN, 5 * MIN, "2026-12-11"),
            ("lumen", 11 * MIN, 20 * MIN, 5 * MIN, "2026-12-11"),
        ],
    );
    f.sessions(
        trap,
        &[
            ("trap", 0, 10 * MIN, 5 * MIN, "2026-12-11"),
            ("trap", 11 * MIN, 20 * MIN, 5 * MIN, "2026-12-11"),
        ],
    );
    let last_trap: i64 = f
        .store
        .connection()
        .query_row("SELECT MAX(id) FROM session", [], |r| r.get(0))
        .unwrap();

    f.store
        .coalesce_sessions_after(SessionId(last_trap))
        .unwrap();
    let games: Vec<String> = f.stored().into_iter().map(|s| s.0).collect();
    assert_eq!(games, ["lumen", "lumen", "trap"]);
}

/// L'agent fusionne une clôture après l'autre : chaque relance rejoint une
/// session déjà fusionnée. Le résultat est celui d'une fusion en une fois,
/// sans que les écarts d'avant reviennent dans le temps lancé.
#[test]
fn merging_one_close_at_a_time_matches_a_single_pass() {
    let lumen: [Session; 4] = [
        ("client", 0, 30 * MIN, 25 * MIN, "2026-12-11"),
        ("client", 31 * MIN, 50 * MIN, 15 * MIN, "2026-12-11"),
        ("client", 51 * MIN, 70 * MIN, 12 * MIN, "2026-12-11"),
        ("client", 71 * MIN + 30_000, 80 * MIN, 6 * MIN, "2026-12-11"),
    ];

    let mut once = Fixture::new();
    let game = once.game("Lumen");
    once.sessions(game, &lumen);
    once.store.coalesce_sessions().unwrap();

    let mut each = Fixture::new();
    let game = each.game("Lumen");
    for session in &lumen {
        each.sessions(game, std::slice::from_ref(session));
        let closed: i64 = each
            .store
            .connection()
            .query_row("SELECT MAX(id) FROM session", [], |r| r.get(0))
            .unwrap();
        each.store
            .coalesce_sessions_after(SessionId(closed))
            .unwrap();
    }

    let gaps = MIN + MIN + (MIN + 30_000);
    let merged = (
        "client".to_string(),
        0,
        80 * MIN,
        58 * MIN,
        80 * MIN - gaps,
        "full".to_string(),
        "2026-12-11".to_string(),
    );
    assert_eq!(once.stored(), std::slice::from_ref(&merged));
    assert_eq!(each.stored(), [merged]);
}

/// La fusion qui suit la clôture d'une session ne lit que les sessions de
/// son jeu : son travail ne grandit pas avec l'historique des autres
/// (docs/perf/demarrage-agent.md). Elle se compte en pas de la machine
/// virtuelle de SQLite, indépendants de la vitesse de la machine.
#[test]
fn merging_after_a_close_reads_only_that_game() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    let steps = |days| {
        let (dir, _read) = crate::test_history::long_history(days);
        let mut store = Store::open(&dir.path().join("t.db")).unwrap();
        let last: i64 = store
            .connection()
            .query_row(
                "SELECT MAX(id) FROM session WHERE origin_game_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let steps = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&steps);
        store
            .conn
            .progress_handler(
                1,
                Some(move || {
                    counter.fetch_add(1, Ordering::Relaxed);
                    false
                }),
            )
            .unwrap();
        store.coalesce_sessions_after(SessionId(last)).unwrap();
        store
            .conn
            .progress_handler(0, None::<fn() -> bool>)
            .unwrap();
        steps.load(Ordering::Relaxed)
    };
    let (short, long) = (steps(200), steps(2000));
    assert!(
        long < short * 2,
        "{short} pas sur 200 jours, {long} sur 2 000"
    );
}
