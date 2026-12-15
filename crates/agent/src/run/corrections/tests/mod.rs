//! T063, T066 : une correction de l'interface change ce que l'agent suit
//! dès le sondage suivant ; un effacement s'annule pendant 8 secondes, puis
//! se purge. Celles d'un programme sont dans `programs`, celles d'un jeu
//! dans `games` ; ici, ce qu'elles partagent.

use std::time::Duration;

use rusqlite::Params;
use rusqlite::types::FromSql;
use tdj_core::model::{GameId, ProgramId, SessionId};
use tdj_core::protocol::{CommandResult, Outcome, UiMessage, Undo};
use tdj_core::testing::{Event, World};
use tdj_core::undo::UNDO_DELAY;

use crate::run::tests::{TestAgent, name, play, start_games};

mod games;
mod programs;
mod wipe;

/// La valeur que rend `sql`, une ligne et une colonne, sur la base de
/// l'agent.
fn scalar<T: FromSql>(agent: &TestAgent, sql: &str, params: impl Params) -> T {
    agent
        .store
        .connection()
        .query_row(sql, params, |r| r.get(0))
        .unwrap()
}

fn games(agent: &TestAgent) -> i64 {
    scalar(agent, "SELECT COUNT(*) FROM game", [])
}

fn game_named(agent: &TestAgent, name: &str) -> GameId {
    GameId(scalar(
        agent,
        "SELECT id FROM game WHERE detected_name = ?1",
        [name],
    ))
}

fn exists(agent: &TestAgent, game: GameId) -> bool {
    scalar(
        agent,
        "SELECT COUNT(*) = 1 FROM game WHERE id = ?1",
        [game.0],
    )
}

fn program_id(agent: &TestAgent, name: &str) -> ProgramId {
    ProgramId(scalar(
        agent,
        "SELECT id FROM program WHERE display_name = ?1",
        [name],
    ))
}

fn closed_session(agent: &TestAgent) -> SessionId {
    SessionId(scalar(
        agent,
        "SELECT id FROM session WHERE is_open = 0",
        [],
    ))
}

fn open_session(agent: &TestAgent) -> SessionId {
    let sql = "SELECT id FROM session WHERE is_open = 1 ORDER BY id LIMIT 1";
    SessionId(scalar(agent, sql, []))
}

/// Le résultat de la correction, qui reprend le numéro de la requête.
fn outcome(agent: &mut TestAgent, message: UiMessage) -> Outcome {
    assert!(message.is_correction(), "pas une correction : {message:?}");
    let CommandResult {
        request_id: echoed,
        outcome,
    } = agent
        .correct(&message)
        .expect("une correction a un résultat");
    assert_eq!(Some(echoed), message.request_id());
    outcome
}

fn undo_of(outcome: Outcome) -> Undo {
    match outcome {
        Outcome::Done { undo: Some(undo) } => undo,
        other => panic!("jeton d'annulation attendu, reçu {other:?}"),
    }
}

fn undo(token: &str) -> UiMessage {
    UiMessage::Undo {
        request_id: 2,
        undo_token: token.to_owned(),
    }
}

/// Hades au premier plan pendant une minute, Stardew Valley derrière.
fn hades(world: &mut World, agent: &mut TestAgent) -> GameId {
    start_games(world);
    world.advance(Duration::ZERO);
    play(agent, world, 60, |_| {});
    assert_eq!(name(&agent.live()), Some("Hades"));
    agent.live().current.unwrap().game_id
}

/// Sondages jusqu'à ce que `done` soit vrai ; ils ne laissent pas passer
/// l'échéance d'une purge.
fn tick_until(agent: &mut TestAgent, world: &mut World, done: impl Fn(&TestAgent) -> bool) {
    let mut waited = Duration::ZERO;
    while !done(agent) {
        assert!(waited <= UNDO_DELAY, "purge attendue à l'échéance");
        let tick = agent.tick();
        world.advance(tick.next);
        waited += tick.next;
    }
}

/// Le programme s'arrête : sa session se clôt sur sa mesure.
fn stop(agent: &mut TestAgent, world: &mut World, pid: u32) {
    world.at(Duration::ZERO, Event::Stop(pid));
    world.advance(Duration::ZERO);
    agent.tick();
}
