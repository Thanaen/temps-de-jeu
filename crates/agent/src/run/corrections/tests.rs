//! T063 : une correction de l'interface change ce que l'agent suit dès le
//! sondage suivant, s'annule pendant 8 secondes, puis se purge, même si
//! l'agent a redémarré entre-temps.

use std::time::Duration;

use tdj_core::launcher::InstalledGame;
use tdj_core::model::{GameId, Launcher, ProgramId};
use tdj_core::platform::Foreground;
use tdj_core::protocol::{CommandResult, ErrorCode, NotGameTarget, Outcome, UiMessage, Undo};
use tdj_core::testing::{Event, World, process};
use tdj_core::undo::UNDO_DELAY;

use super::super::tests::{
    FakeSteam, START, TestAgent, agent_full, name, play, rows, setup, start_games,
};

/// Le résultat de la correction, qui reprend le numéro de la requête.
pub(super) fn outcome(agent: &mut TestAgent, message: UiMessage) -> Outcome {
    let request_id = match &message {
        UiMessage::MarkNotGame { request_id, .. }
        | UiMessage::MarkGame { request_id, .. }
        | UiMessage::RestoreDismissed { request_id, .. }
        | UiMessage::RenameGame { request_id, .. }
        | UiMessage::MergeGames { request_id, .. }
        | UiMessage::SplitGame { request_id, .. }
        | UiMessage::DeleteSession { request_id, .. }
        | UiMessage::DeleteGame { request_id, .. }
        | UiMessage::Undo { request_id, .. } => *request_id,
        other => panic!("pas une correction : {other:?}"),
    };
    let CommandResult {
        request_id: echoed,
        outcome,
    } = agent
        .correct(&message)
        .expect("une correction a un résultat");
    assert_eq!(echoed, request_id);
    outcome
}

pub(super) fn undo_of(outcome: Outcome) -> Undo {
    match outcome {
        Outcome::Done { undo: Some(undo) } => undo,
        other => panic!("jeton d'annulation attendu, reçu {other:?}"),
    }
}

pub(super) fn undo(token: &str) -> UiMessage {
    UiMessage::Undo {
        request_id: 2,
        undo_token: token.to_owned(),
    }
}

fn not_game(target: NotGameTarget) -> UiMessage {
    UiMessage::MarkNotGame {
        request_id: 1,
        target,
    }
}

fn game_target(game: GameId) -> NotGameTarget {
    NotGameTarget::Game { game_id: game }
}

fn program_target(program: ProgramId) -> NotGameTarget {
    NotGameTarget::Program {
        program_id: program,
    }
}

pub(super) fn games(agent: &TestAgent) -> i64 {
    let sql = "SELECT COUNT(*) FROM game";
    agent
        .store
        .connection()
        .query_row(sql, [], |r| r.get(0))
        .unwrap()
}

fn program_id(agent: &TestAgent, name: &str) -> ProgramId {
    let sql = "SELECT id FROM program WHERE display_name = ?1";
    ProgramId(
        agent
            .store
            .connection()
            .query_row(sql, [name], |r| r.get(0))
            .unwrap(),
    )
}

/// Un programme inconnu lancé sous Wine, au premier plan : non reconnu dès
/// le premier sondage.
fn start_unknown(world: &mut World) {
    let mut wine = process(1, "C:/Jeux/Inconnu/inconnu.exe");
    wine.runs_under_wine = true;
    world
        .at(Duration::ZERO, Event::Start(wine))
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
}

/// Hades au premier plan pendant une minute, Stardew Valley derrière.
pub(super) fn hades(world: &mut World, agent: &mut TestAgent) -> GameId {
    start_games(world);
    world.advance(Duration::ZERO);
    play(agent, world, 60, |_| {});
    assert_eq!(name(&agent.live()), Some("Hades"));
    agent.live().current.unwrap().game_id
}

/// Sondages jusqu'à ce que `done` soit vrai ; ils ne laissent pas passer
/// l'échéance d'une purge.
pub(super) fn tick_until(
    agent: &mut TestAgent,
    world: &mut World,
    done: impl Fn(&TestAgent) -> bool,
) {
    let mut waited = Duration::ZERO;
    while !done(agent) {
        assert!(waited <= UNDO_DELAY, "purge attendue à l'échéance");
        let tick = agent.tick();
        world.advance(tick.next);
        waited += tick.next;
    }
}

#[test]
fn a_running_game_marked_not_a_game_stops_at_once_and_comes_back_on_undo() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let played = agent.live().today_active_ms;
    assert!(played > 0);
    let token = undo_of(outcome(&mut agent, not_game(game_target(game)))).token;
    agent.tick();
    let live = agent.live();
    assert_eq!(name(&live), Some("Stardew Valley"));
    // Stardew Valley n'a jamais eu le premier plan : le temps de Hades est
    // sorti du total.
    assert_eq!(live.today_active_ms, 0);

    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Done { undo: None }
    );
    play(&mut agent, &mut world, 10, |_| {});
    let live = agent.live();
    assert_eq!(name(&live), Some("Hades"));
    assert!(live.today_active_ms >= played);
    // Un jeton ne sert qu'une fois.
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

#[test]
fn a_dismissal_nobody_undoes_is_purged_at_its_deadline() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    assert_eq!(games(&agent), 2);
    let token = undo_of(outcome(&mut agent, not_game(game_target(game)))).token;
    tick_until(&mut agent, &mut world, |agent| games(agent) == 1);
    play(&mut agent, &mut world, 30, |agent| {
        assert_eq!(name(&agent.live()), Some("Stardew Valley"));
    });
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

/// Un clic d'annulation arrivé trop tard (réveil de veille, file
/// d'attente) est refusé et n'empêche pas la purge.
#[test]
fn a_late_undo_is_refused_and_the_purge_still_happens() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let token = undo_of(outcome(&mut agent, not_game(game_target(game)))).token;
    world.advance(UNDO_DELAY + Duration::from_secs(1));
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Invalid)
    );
    agent.tick();
    assert_eq!(games(&agent), 1);
}

/// L'agent redémarre pendant le délai d'annulation : le nouvel agent purge
/// à l'échéance, et le jeton de l'ancien ne vaut rien.
#[test]
fn a_restart_within_the_undo_delay_still_purges_at_the_deadline() {
    let (dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let token = undo_of(outcome(&mut agent, not_game(game_target(game)))).token;
    agent.tick();
    agent.stop();
    drop(agent);
    world.advance(Duration::from_secs(2));
    let mut agent = agent_full(&dir, &world, world.autostart(), Vec::new());
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Invalid)
    );
    tick_until(&mut agent, &mut world, |agent| games(agent) == 1);
}

/// Le premier exécutable d'un jeu qui en a deux est écarté : la session
/// passe à l'autre, et rien de ce qu'il joue ensuite n'est perdu à la
/// purge.
#[test]
fn dismissing_the_first_program_of_a_running_game_keeps_the_other_one_counted() {
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(START);
    let steam = FakeSteam::default();
    steam.0.lock().unwrap().push(InstalledGame {
        launcher: Launcher::Steam,
        external_id: "4000".into(),
        name: "Prototype Lumen".into(),
        install_dirs: vec!["C:/Steam/steamapps/common/Lumen".into()],
        executables: Vec::new(),
    });
    let mut agent = agent_full(&dir, &world, world.autostart(), vec![Box::new(steam)]);
    world
        .at(
            Duration::ZERO,
            Event::Start(process(1, "C:/Steam/steamapps/common/Lumen/Lumen.exe")),
        )
        .at(
            Duration::ZERO,
            Event::Start(process(
                2,
                "C:/Steam/steamapps/common/Lumen/LumenHelper.exe",
            )),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(2)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 30, |_| {});
    assert_eq!(rows(&agent).len(), 1);

    let lumen = program_id(&agent, "Lumen");
    undo_of(outcome(&mut agent, not_game(program_target(lumen))));
    tick_until(&mut agent, &mut world, |agent| rows(agent).len() == 1);
    play(&mut agent, &mut world, 120, |_| {});
    let live = agent.live();
    assert_eq!(name(&live), Some("Prototype Lumen"));
    // Seule reste la session de LumenHelper, ouverte, avec ses deux minutes.
    let rows = rows(&agent);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].2);
    assert!(
        (110_000..=125_000).contains(&live.today_active_ms),
        "{live:?}"
    );
}

#[test]
fn an_unrecognized_program_marked_as_a_game_becomes_the_current_game() {
    let (_dir, mut world, mut agent) = setup();
    start_unknown(&mut world);
    play(&mut agent, &mut world, 30, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 1);
    let message = UiMessage::MarkGame {
        request_id: 3,
        program_id: program_id(&agent, "inconnu"),
        game_id: None,
    };
    assert_eq!(outcome(&mut agent, message), Outcome::Done { undo: None });
    // Le sondage suivant dit aux écrans de relire la base.
    assert!(agent.tick().wrote);
    play(&mut agent, &mut world, 10, |_| {});
    let live = agent.live();
    assert_eq!(live.unrecognized_pending, 0);
    assert_eq!(name(&live), Some("inconnu"));
    // Les 30 secondes d'avant la correction comptent pour le jeu.
    assert!(live.today_active_ms >= 30_000);
}

/// Ce que l'écran des programmes non reconnus liste : nom et secondes
/// observées.
fn proposed(dir: &tempfile::TempDir) -> Vec<(String, u64)> {
    tdj_store::ReadStore::open(&dir.path().join("t.db"))
        .unwrap()
        .unrecognized_programs()
        .unwrap()
        .into_iter()
        .map(|p| (p.name, p.observed.as_secs()))
        .collect()
}

fn restore(agent: &mut TestAgent, program: ProgramId) -> Outcome {
    let message = UiMessage::RestoreDismissed {
        request_id: 4,
        program_id: program,
    };
    outcome(agent, message)
}

/// Le programme s'arrête : sa session se clôt sur sa mesure.
pub(super) fn stop(agent: &mut TestAgent, world: &mut World, pid: u32) {
    world.at(Duration::ZERO, Event::Stop(pid));
    world.advance(Duration::ZERO);
    agent.tick();
}

/// FR-024 : un jeu que le catalogue connaît, écarté puis proposé de
/// nouveau, revient parmi les non reconnus quand il tourne, sans redevenir
/// un jeu suivi d'office.
#[test]
fn a_catalog_game_offered_again_is_proposed_not_tracked() {
    let (dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    undo_of(outcome(&mut agent, not_game(game_target(game))));
    tick_until(&mut agent, &mut world, |agent| games(agent) == 1);
    let program = program_id(&agent, "Hades");
    // Écarté pour de bon : pas suivi, rien à proposer.
    play(&mut agent, &mut world, 5, |_| {});
    assert_eq!(name(&agent.live()), Some("Stardew Valley"));

    assert_eq!(restore(&mut agent, program), Outcome::Done { undo: None });
    play(&mut agent, &mut world, 30, |agent| {
        assert_eq!(name(&agent.live()), Some("Stardew Valley"));
    });
    assert_eq!(agent.live().unrecognized_pending, 1);
    assert_eq!(games(&agent), 1);
    stop(&mut agent, &mut world, 1);
    let listed = proposed(&dir);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].0, "Hades");
    assert!((20..=30).contains(&listed[0].1), "{listed:?}");
    // Il est proposé : il n'y a plus rien à rétablir.
    assert_eq!(
        restore(&mut agent, program),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

/// Un programme que seuls des indices signalaient revient de la même
/// façon.
#[test]
fn a_dismissed_program_offered_again_is_proposed_while_it_runs() {
    let (dir, mut world, mut agent) = setup();
    start_unknown(&mut world);
    play(&mut agent, &mut world, 10, |_| {});
    let program = program_id(&agent, "inconnu");
    undo_of(outcome(&mut agent, not_game(program_target(program))));
    play(&mut agent, &mut world, 20, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 0);
    assert_eq!(proposed(&dir), []);

    assert_eq!(restore(&mut agent, program), Outcome::Done { undo: None });
    play(&mut agent, &mut world, 30, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 1);
    stop(&mut agent, &mut world, 1);
    let listed = proposed(&dir);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].0, "inconnu");
    assert!((20..=30).contains(&listed[0].1), "{listed:?}");
    assert_eq!(
        restore(&mut agent, program),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

#[test]
fn a_correction_of_a_missing_program_is_refused() {
    let (_dir, _world, mut agent) = setup();
    let missing = UiMessage::MarkGame {
        request_id: 5,
        program_id: ProgramId(404),
        game_id: None,
    };
    assert_eq!(
        outcome(&mut agent, missing),
        Outcome::Failed(ErrorCode::NotFound)
    );
}

#[test]
fn other_commands_are_left_to_the_command_handler() {
    let (_dir, _world, mut agent) = setup();
    assert_eq!(agent.correct(&UiMessage::Quit { request_id: 6 }), None);
}

/// La base refuse l'annulation : l'échec est dit, et le jeton reste valable
/// pour un nouvel essai avant l'échéance.
#[test]
fn an_undo_the_store_could_not_write_can_be_retried() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let token = undo_of(outcome(&mut agent, not_game(game_target(game)))).token;
    let sql = &agent.store.connection();
    sql.execute_batch(
        "CREATE TRIGGER refuse BEFORE UPDATE ON program BEGIN SELECT RAISE(ABORT, 'disque'); END;",
    )
    .unwrap();
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Internal)
    );
    let sql = &agent.store.connection();
    sql.execute_batch("DROP TRIGGER refuse;").unwrap();
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Done { undo: None }
    );
}

/// Une purge que la base refuse est retentée plus tard, sans sondages
/// rapprochés entre-temps.
#[test]
fn a_purge_the_store_refused_is_retried_without_spinning() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    undo_of(outcome(&mut agent, not_game(game_target(game))));
    let sql = &agent.store.connection();
    sql.execute_batch(
        "CREATE TRIGGER refuse BEFORE DELETE ON session BEGIN SELECT RAISE(ABORT, 'disque'); END;",
    )
    .unwrap();
    let mut ticks = 0;
    play(&mut agent, &mut world, 50, |_| ticks += 1);
    assert!(ticks <= 12, "{ticks} sondages en 50 s");
    assert_eq!(games(&agent), 2);
    let sql = &agent.store.connection();
    sql.execute_batch("DROP TRIGGER refuse;").unwrap();
    play(&mut agent, &mut world, 30, |_| {});
    assert_eq!(games(&agent), 1);
}

/// Une écriture hors des corrections (un réglage) ne fait pas relire la
/// base aux écrans une seconde fois.
#[test]
fn only_corrections_make_the_next_tick_report_a_write() {
    let (_dir, _world, mut agent) = setup();
    agent.tick();
    agent.store.set_internet_access(false).unwrap();
    assert!(!agent.tick().wrote);
}
