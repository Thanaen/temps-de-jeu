//! T063 : une correction de l'interface change ce que l'agent suit dès le
//! sondage suivant, s'annule pendant 8 secondes, puis se purge.

use std::time::Duration;

use tdj_core::model::{GameId, ProgramId};
use tdj_core::platform::Foreground;
use tdj_core::protocol::{CommandResult, ErrorCode, NotGameTarget, Outcome, UiMessage, Undo};
use tdj_core::testing::{Event, World, process};
use tdj_core::undo::UNDO_DELAY;

use super::super::tests::{TestAgent, name, play, setup, start_games};

fn outcome(agent: &mut TestAgent, message: UiMessage) -> Outcome {
    match agent.correct(&message) {
        Some(CommandResult {
            request_id: 1,
            outcome,
        }) => outcome,
        other => panic!("résultat de la requête 1 attendu, reçu {other:?}"),
    }
}

fn undo_of(outcome: Outcome) -> Undo {
    match outcome {
        Outcome::Done { undo: Some(undo) } => undo,
        other => panic!("jeton d'annulation attendu, reçu {other:?}"),
    }
}

fn games(agent: &TestAgent) -> i64 {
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

fn not_game(game: GameId) -> UiMessage {
    UiMessage::MarkNotGame {
        request_id: 1,
        target: NotGameTarget::Game { game_id: game },
    }
}

/// Un programme inconnu lancé sous Wine : non reconnu dès le premier sondage.
fn start_unknown(world: &mut World) {
    let mut wine = process(1, "C:/Jeux/Inconnu/inconnu.exe");
    wine.runs_under_wine = true;
    world
        .at(Duration::ZERO, Event::Start(wine))
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
}

fn hades(world: &mut World, agent: &mut TestAgent) -> GameId {
    start_games(world);
    world.advance(Duration::ZERO);
    play(agent, world, 60, |_| {});
    assert_eq!(name(&agent.live()), Some("Hades"));
    agent.live().current.unwrap().game_id
}

#[test]
fn a_running_game_marked_not_a_game_stops_at_once_and_comes_back_on_undo() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let played = agent.live().today_active_ms;
    assert!(played > 0);
    let undo = undo_of(outcome(&mut agent, not_game(game)));
    agent.tick();
    let live = agent.live();
    assert_eq!(name(&live), Some("Stardew Valley"));
    // Stardew Valley n'a jamais eu le premier plan : le temps de Hades est
    // sorti du total.
    assert_eq!(live.today_active_ms, 0);

    let message = UiMessage::Undo {
        request_id: 1,
        undo_token: undo.token.clone(),
    };
    assert_eq!(
        outcome(&mut agent, message.clone()),
        Outcome::Done { undo: None }
    );
    play(&mut agent, &mut world, 10, |_| {});
    let live = agent.live();
    assert_eq!(name(&live), Some("Hades"));
    assert!(live.today_active_ms >= played);
    // Un jeton ne sert qu'une fois.
    assert_eq!(
        outcome(&mut agent, message),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

#[test]
fn a_dismissal_nobody_undoes_is_purged_at_its_deadline() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    assert_eq!(games(&agent), 2);
    let undo = undo_of(outcome(&mut agent, not_game(game)));
    // Le sondage ne laisse pas passer l'échéance.
    let mut waited = Duration::ZERO;
    while games(&agent) == 2 {
        let tick = agent.tick();
        assert!(waited <= UNDO_DELAY, "purge attendue à l'échéance");
        world.advance(tick.next);
        waited += tick.next;
    }
    assert_eq!(games(&agent), 1);
    play(&mut agent, &mut world, 30, |agent| {
        assert_eq!(name(&agent.live()), Some("Stardew Valley"));
    });
    let message = UiMessage::Undo {
        request_id: 1,
        undo_token: undo.token,
    };
    assert_eq!(
        outcome(&mut agent, message),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

#[test]
fn an_unrecognized_program_marked_as_a_game_becomes_the_current_game() {
    let (_dir, mut world, mut agent) = setup();
    start_unknown(&mut world);
    play(&mut agent, &mut world, 30, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 1);
    let message = UiMessage::MarkGame {
        request_id: 1,
        program_id: program_id(&agent, "inconnu"),
        game_id: None,
    };
    assert_eq!(outcome(&mut agent, message), Outcome::Done { undo: None });
    assert_eq!(agent.live().unrecognized_pending, 0);
    play(&mut agent, &mut world, 10, |_| {});
    let live = agent.live();
    assert_eq!(name(&live), Some("inconnu"));
    // Les 30 secondes d'avant la correction comptent pour le jeu.
    assert!(live.today_active_ms >= 30_000);
}

#[test]
fn a_dismissed_program_offered_again_is_proposed_while_it_runs() {
    let (_dir, mut world, mut agent) = setup();
    start_unknown(&mut world);
    play(&mut agent, &mut world, 10, |_| {});
    let program = program_id(&agent, "inconnu");
    let message = UiMessage::MarkNotGame {
        request_id: 1,
        target: NotGameTarget::Program {
            program_id: program,
        },
    };
    undo_of(outcome(&mut agent, message));
    play(&mut agent, &mut world, 20, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 0);

    let message = UiMessage::RestoreDismissed {
        request_id: 1,
        program_id: program,
    };
    assert_eq!(
        outcome(&mut agent, message.clone()),
        Outcome::Done { undo: None }
    );
    play(&mut agent, &mut world, 10, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 1);
    // De nouveau proposé : il n'y a plus rien à rétablir.
    assert_eq!(
        outcome(&mut agent, message),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

#[test]
fn other_commands_are_not_corrections() {
    let (_dir, _world, mut agent) = setup();
    assert_eq!(agent.correct(&UiMessage::Quit { request_id: 1 }), None);
    let missing = UiMessage::MarkGame {
        request_id: 1,
        program_id: ProgramId(404),
        game_id: None,
    };
    assert_eq!(
        outcome(&mut agent, missing),
        Outcome::Failed(ErrorCode::NotFound)
    );
}
