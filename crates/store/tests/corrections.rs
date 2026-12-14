//! T062 : transitions de `program.state` (data-model.md) et délai
//! d'annulation de 8 secondes (FR-020, FR-021, FR-024).

use std::time::Duration;

use tdj_core::identity::Title;
use tdj_core::model::{
    Detection, GameId, Precision, ProgramId, ProgramState, SessionId, SourceKind,
};
use tdj_core::protocol::NotGameTarget;
use tdj_core::undo::UNDO_DELAY;
use tdj_store::{Error, NewSession, ReadStore, Refused, SessionProgress, Store};

const NOW: i64 = 1_765_000_000_000;
const DELAY: i64 = UNDO_DELAY.as_millis() as i64;

/// Le refus d'une correction, ou l'échec du test.
fn refused<T: std::fmt::Debug>(result: tdj_store::Result<T>) -> Refused {
    match result {
        Err(Error::Refused(refused)) => refused,
        other => panic!("refus attendu, reçu {other:?}"),
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    store: Store,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join(tdj_store::DATABASE_FILE)).unwrap();
        Fixture { dir, store }
    }

    fn read(&self) -> ReadStore {
        ReadStore::open(&self.dir.path().join(tdj_store::DATABASE_FILE)).unwrap()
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

    /// Un programme et une session close d'une heure, dont 50 minutes
    /// actives.
    fn played(&self, identity: &str, game: Option<GameId>) -> ProgramId {
        let program = self
            .store
            .find_or_create_program(identity, identity, game)
            .unwrap()
            .id;
        let session = self.session(program);
        self.store
            .close_session(
                session,
                &SessionProgress {
                    ended_at_ms: NOW - 1_000,
                    active_ms: 50 * 60_000,
                    launched_ms: 60 * 60_000,
                    precision: Precision::Full,
                },
            )
            .unwrap();
        program
    }

    fn session(&self, program_id: ProgramId) -> SessionId {
        self.store
            .open_session(&NewSession {
                program_id,
                started_at_ms: NOW - 3_600_000,
                local_date: "2025-12-06",
                utc_offset_min: 60,
                detection: Detection::Heuristic,
                precision: Precision::Full,
            })
            .unwrap()
    }

    fn state(&self, identity: &str) -> Option<(ProgramState, Option<GameId>, bool)> {
        self.store
            .program(identity)
            .unwrap()
            .map(|p| (p.state, p.game_id, p.decided_by_user))
    }

    /// Temps actif que la fiche du jeu compte.
    fn counted(&self, game: GameId) -> Option<Duration> {
        self.read().game_detail(game).unwrap().map(|d| d.active)
    }

    fn sessions(&self) -> i64 {
        self.store
            .connection()
            .query_row("SELECT COUNT(*) FROM session", [], |r| r.get(0))
            .unwrap()
    }
}

#[test]
fn an_unrecognized_program_becomes_a_new_game_with_its_time() {
    let mut f = Fixture::new();
    let program = f.played("c:/jeux/trap.exe", None);
    assert_eq!(f.store.unrecognized_pending().unwrap(), 1);

    let identity = f.store.mark_game(program, None, NOW).unwrap();
    assert_eq!(identity, "c:/jeux/trap.exe");
    let Some((ProgramState::Game, Some(game), true)) = f.state("c:/jeux/trap.exe") else {
        panic!("jeu tranché par l'utilisateur attendu");
    };
    assert_eq!(f.counted(game), Some(Duration::from_secs(50 * 60)));
    assert_eq!(f.store.unrecognized_pending().unwrap(), 0);
}

#[test]
fn an_unrecognized_program_can_join_an_existing_game() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    f.played("c:/jeux/lumen/lumen.exe", Some(lumen));
    let helper = f.played("c:/jeux/lumen/lumen-dx12.exe", None);

    f.store.mark_game(helper, Some(lumen), NOW).unwrap();
    assert_eq!(
        f.state("c:/jeux/lumen/lumen-dx12.exe"),
        Some((ProgramState::Game, Some(lumen), true))
    );
    assert_eq!(f.counted(lumen), Some(Duration::from_secs(100 * 60)));
}

#[test]
fn not_a_game_leaves_the_stats_at_once_and_is_undone_exactly() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    f.played("c:/jeux/lumen/lumen.exe", Some(lumen));

    let dismissal = f
        .store
        .dismiss(NotGameTarget::Game { game_id: lumen }, NOW)
        .unwrap();
    // Huit secondes pour annuler (FR-020).
    assert_eq!(dismissal.until, NOW + 8_000);
    assert_eq!(
        f.state("c:/jeux/lumen/lumen.exe"),
        Some((ProgramState::Dismissed, Some(lumen), true))
    );
    assert_eq!(f.counted(lumen).unwrap_or_default(), Duration::ZERO);

    assert!(f.store.undo_dismissal(&dismissal).unwrap());
    // L'état exact d'avant : un jeu détecté, que l'utilisateur n'a pas tranché.
    assert_eq!(
        f.state("c:/jeux/lumen/lumen.exe"),
        Some((ProgramState::Game, Some(lumen), false))
    );
    assert_eq!(f.counted(lumen), Some(Duration::from_secs(50 * 60)));
    // Rien à purger une fois annulé.
    assert!(f.store.purge_expired(NOW + DELAY).unwrap().is_empty());
}

#[test]
fn a_dismissed_game_is_erased_once_the_delay_is_over() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    let epic = f.game("Lumen Epic");
    f.played("c:/jeux/lumen/lumen.exe", Some(lumen));
    f.played("d:/epic/lumen/lumen.exe", Some(epic));
    f.store
        .connection()
        .execute(
            "UPDATE game SET merged_into = ?1 WHERE id = ?2",
            [lumen.0, epic.0],
        )
        .unwrap();

    let dismissal = f
        .store
        .dismiss(NotGameTarget::Game { game_id: lumen }, NOW)
        .unwrap();
    // Le programme du jeu fusionné dans celui-ci part avec lui.
    assert_eq!(dismissal.identities().count(), 2);

    assert!(f.store.purge_expired(NOW + DELAY - 1).unwrap().is_empty());
    let report = f.store.purge_expired(NOW + DELAY).unwrap();
    assert_eq!(report.sessions, 2);
    assert_eq!(f.sessions(), 0);
    // Réduits à leur nom pour ne plus être proposés (FR-042).
    assert_eq!(
        f.state("c:/jeux/lumen/lumen.exe"),
        Some((ProgramState::Dismissed, None, true))
    );
    assert_eq!(f.counted(lumen), None);
    assert_eq!(f.counted(epic), None);
    // Trop tard pour annuler.
    assert!(!f.store.undo_dismissal(&dismissal).unwrap());
}

/// Les programmes que l'écran des non reconnus montre, avec leur temps.
fn proposed(f: &Fixture) -> Vec<(String, Duration)> {
    f.read()
        .unrecognized_programs()
        .unwrap()
        .into_iter()
        .map(|p| (p.name, p.observed))
        .collect()
}

#[test]
fn a_dismissed_program_can_be_offered_again_after_the_delay() {
    let mut f = Fixture::new();
    let program = f.played("c:/outils/capture.exe", None);
    f.store
        .dismiss(
            NotGameTarget::Program {
                program_id: program,
            },
            NOW,
        )
        .unwrap();
    assert_eq!(f.store.unrecognized_pending().unwrap(), 0);
    // Pendant le délai d'annulation, c'est l'annulation qui sert.
    assert_eq!(
        refused(f.store.restore_dismissed(program)),
        Refused::Invalid
    );

    f.store.purge_expired(NOW + DELAY).unwrap();
    assert_eq!(
        f.store.restore_dismissed(program).unwrap(),
        "c:/outils/capture.exe"
    );
    // Il n'est plus écarté : rien à rétablir une seconde fois.
    assert_eq!(
        refused(f.store.restore_dismissed(program)),
        Refused::Invalid
    );
    // Non reconnu, tranché par l'utilisateur, mais pas encore proposé :
    // il n'a pas tourné depuis.
    assert_eq!(
        f.state("c:/outils/capture.exe"),
        Some((ProgramState::Unrecognized, None, true))
    );
    assert_eq!(f.store.unrecognized_pending().unwrap(), 0);
    assert_eq!(proposed(&f), []);

    // Il tourne de nouveau : il est proposé, avec ce temps-là seulement.
    let session = f.session(program);
    f.store
        .close_session(
            session,
            &SessionProgress {
                ended_at_ms: NOW,
                active_ms: 20 * 60_000,
                launched_ms: 30 * 60_000,
                precision: Precision::Full,
            },
        )
        .unwrap();
    assert_eq!(f.store.unrecognized_pending().unwrap(), 1);
    assert_eq!(
        proposed(&f),
        [(
            "c:/outils/capture.exe".to_owned(),
            Duration::from_secs(20 * 60)
        )]
    );
}

/// Un jeu du catalogue écarté puis proposé de nouveau n'est pas promu par
/// le catalogue : la décision revient à l'utilisateur (FR-024).
#[test]
fn a_program_offered_again_is_not_promoted_by_a_catalog() {
    let mut f = Fixture::new();
    let hades = f.game("Hades");
    let program = f.played("c:/jeux/hades/hades.exe", Some(hades));
    f.store
        .dismiss(NotGameTarget::Game { game_id: hades }, NOW)
        .unwrap();
    f.store.purge_expired(NOW + DELAY).unwrap();
    f.store.restore_dismissed(program).unwrap();

    let again = f.game("Hades");
    assert!(!f.store.promote_to_game(program, again).unwrap());
    assert_eq!(
        f.state("c:/jeux/hades/hades.exe"),
        Some((ProgramState::Unrecognized, None, true))
    );
    // « C'est un jeu » reste possible.
    f.store.mark_game(program, Some(again), NOW).unwrap();
    assert_eq!(
        f.state("c:/jeux/hades/hades.exe"),
        Some((ProgramState::Game, Some(again), true))
    );
}

#[test]
fn corrections_contrary_to_the_state_are_refused() {
    let mut f = Fixture::new();
    let lumen = f.game("Lumen");
    let game_program = f.played("c:/jeux/lumen/lumen.exe", Some(lumen));
    let unknown = ProgramId(999);

    assert_eq!(
        refused(f.store.mark_game(unknown, None, NOW)),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.mark_game(game_program, None, NOW)),
        Refused::Invalid
    );
    assert_eq!(
        refused(f.store.dismiss(
            NotGameTarget::Game {
                game_id: GameId(999)
            },
            NOW
        )),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.restore_dismissed(game_program)),
        Refused::Invalid
    );
    let target = NotGameTarget::Program {
        program_id: game_program,
    };
    f.store.dismiss(target, NOW).unwrap();
    assert_eq!(refused(f.store.dismiss(target, NOW)), Refused::Invalid);
    // Un jeu sans programme à écarter.
    let empty = f.game("Celeste");
    assert_eq!(
        refused(f.store.dismiss(NotGameTarget::Game { game_id: empty }, NOW)),
        Refused::Invalid
    );
    let unrecognized = f.played("c:/jeux/trap.exe", None);
    assert_eq!(
        refused(f.store.mark_game(unrecognized, Some(GameId(999)), NOW)),
        Refused::NotFound
    );
}
