//! T065, T066 : les corrections d'un jeu changent l'état en direct dès le
//! sondage suivant ; une suppression s'annule pendant 8 secondes, puis se
//! purge, et un jeu supprimé qui tourne encore repart de zéro.

use tdj_core::clock::Clock;

use tdj_core::model::{GameId, SessionId};
use tdj_core::protocol::{ErrorCode, Outcome, UiMessage};
use tdj_core::undo::UNDO_DELAY;

use super::super::tests::{START, TestAgent, name, play, rows, setup};
use super::tests::{games, hades, outcome, stop, tick_until, undo, undo_of};

fn game_named(agent: &TestAgent, name: &str) -> GameId {
    let sql = "SELECT id FROM game WHERE detected_name = ?1";
    GameId(
        agent
            .store
            .connection()
            .query_row(sql, [name], |r| r.get(0))
            .unwrap(),
    )
}

fn exists(agent: &TestAgent, game: GameId) -> bool {
    let sql = "SELECT COUNT(*) FROM game WHERE id = ?1";
    let n: i64 = agent
        .store
        .connection()
        .query_row(sql, [game.0], |r| r.get(0))
        .unwrap();
    n == 1
}

fn closed_session(agent: &TestAgent) -> SessionId {
    let sql = "SELECT id FROM session WHERE is_open = 0";
    SessionId(
        agent
            .store
            .connection()
            .query_row(sql, [], |r| r.get(0))
            .unwrap(),
    )
}

fn open_session(agent: &TestAgent) -> SessionId {
    let sql = "SELECT id FROM session WHERE is_open = 1 ORDER BY id LIMIT 1";
    SessionId(
        agent
            .store
            .connection()
            .query_row(sql, [], |r| r.get(0))
            .unwrap(),
    )
}

fn rename(game: GameId, name: &str) -> UiMessage {
    UiMessage::RenameGame {
        request_id: 10,
        game_id: game,
        name: name.into(),
    }
}

fn merge(source: GameId, target: GameId) -> UiMessage {
    UiMessage::MergeGames {
        request_id: 11,
        source_id: source,
        target_id: target,
    }
}

fn split(game: GameId) -> UiMessage {
    UiMessage::SplitGame {
        request_id: 12,
        game_id: game,
    }
}

fn delete_session(session: SessionId) -> UiMessage {
    UiMessage::DeleteSession {
        request_id: 13,
        session_id: session,
    }
}

fn delete_game(game: GameId) -> UiMessage {
    UiMessage::DeleteGame {
        request_id: 14,
        game_id: game,
    }
}

const DONE: Outcome = Outcome::Done { undo: None };

#[test]
fn a_renamed_running_game_shows_its_new_name_at_once() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    assert_eq!(outcome(&mut agent, rename(game, " Hades II ")), DONE);
    // Le sondage suivant dit aux écrans de relire la base.
    assert!(agent.tick().wrote);
    assert_eq!(name(&agent.live()), Some("Hades II"));
    assert_eq!(outcome(&mut agent, rename(game, "")), DONE);
    agent.tick();
    assert_eq!(name(&agent.live()), Some("Hades"));
    assert_eq!(
        outcome(&mut agent, rename(GameId(404), "X")),
        Outcome::Failed(ErrorCode::NotFound)
    );
}

#[test]
fn a_running_game_merged_then_split_is_shown_under_each_in_turn() {
    let (_dir, mut world, mut agent) = setup();
    let hades = hades(&mut world, &mut agent);
    let stardew = game_named(&agent, "Stardew Valley");
    let played = agent.live().today_active_ms;

    assert_eq!(outcome(&mut agent, merge(hades, stardew)), DONE);
    assert!(agent.tick().wrote);
    let live = agent.live();
    let current = live.current.clone().unwrap();
    assert_eq!(
        (current.game_id, current.name.as_str()),
        (stardew, "Stardew Valley")
    );
    // Le temps de Hades compte toujours, pour Stardew Valley.
    assert!(live.today_active_ms >= played, "{live:?}");

    assert_eq!(outcome(&mut agent, split(hades)), DONE);
    agent.tick();
    let current = agent.live().current.unwrap();
    assert_eq!((current.game_id, current.name.as_str()), (hades, "Hades"));
    assert_eq!(
        outcome(&mut agent, merge(hades, hades)),
        Outcome::Failed(ErrorCode::Invalid)
    );
    assert_eq!(
        outcome(&mut agent, split(hades)),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

/// La base ne sait pas relire le nom ni le total après une correction : le
/// jeu en cours reste affiché et compté, sur ce qu'elle avait lu, puis tout
/// est relu dès qu'elle le peut.
#[test]
fn a_failed_read_keeps_the_running_game_shown_and_counted() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let before = agent.live();
    let sql = agent.store.connection();
    sql.execute_batch("ALTER TABLE game_metadata RENAME TO illisible")
        .unwrap();
    assert_eq!(outcome(&mut agent, rename(game, "Hades II")), DONE);
    agent.tick();
    let live = agent.live();
    assert_eq!(name(&live), Some("Hades"));
    assert!(live.today_active_ms >= before.today_active_ms, "{live:?}");

    let sql = agent.store.connection();
    sql.execute_batch("ALTER TABLE illisible RENAME TO game_metadata")
        .unwrap();
    agent.tick();
    assert_eq!(name(&agent.live()), Some("Hades II"));
}

/// FR-003 : deux jeux qui tournent, fusionnés, n'ont plus qu'une session,
/// celle du jeu qui absorbe ; séparés, chacun reprend la sienne.
#[test]
fn two_running_games_merged_share_one_session_until_split() {
    let (_dir, mut world, mut agent) = setup();
    let hades = hades(&mut world, &mut agent);
    let stardew = game_named(&agent, "Stardew Valley");
    let open = |agent: &TestAgent| rows(agent).iter().filter(|row| row.2).count();
    assert_eq!(open(&agent), 2);

    assert_eq!(outcome(&mut agent, merge(hades, stardew)), DONE);
    agent.tick();
    assert_eq!(open(&agent), 1, "{:?}", rows(&agent));
    play(&mut agent, &mut world, 30, |agent| {
        assert_eq!(open(agent), 1, "{:?}", rows(agent));
    });
    // Le temps de Hades va désormais à la session de Stardew Valley.
    let current = agent.live().current.unwrap();
    assert_eq!(
        (current.game_id, current.session_started_at),
        (stardew, START.0)
    );
    assert!(current.active_ms >= 25_000, "{current:?}");

    let split_at = world.clock().now().0;
    assert_eq!(outcome(&mut agent, split(hades)), DONE);
    agent.tick();
    assert_eq!(open(&agent), 2, "{:?}", rows(&agent));
    let current = agent.live().current.unwrap();
    assert_eq!(current.game_id, hades);
    assert!(current.session_started_at >= split_at, "{current:?}");
}

#[test]
fn a_deleted_session_leaves_the_total_and_comes_back_on_undo() {
    let (_dir, mut world, mut agent) = setup();
    hades(&mut world, &mut agent);
    stop(&mut agent, &mut world, 1);
    let played = agent.live().today_active_ms;
    assert!(played >= 50_000, "{played}");
    let session = closed_session(&agent);

    let token = undo_of(outcome(&mut agent, delete_session(session))).token;
    assert!(agent.tick().wrote);
    assert_eq!(agent.live().today_active_ms, 0);
    assert_eq!(outcome(&mut agent, undo(&token)), DONE);
    agent.tick();
    assert_eq!(agent.live().today_active_ms, played);

    // Sans annulation, la session est effacée à l'échéance ; le jeu reste.
    let sessions = rows(&agent).len();
    undo_of(outcome(&mut agent, delete_session(session)));
    tick_until(&mut agent, &mut world, |agent| {
        rows(agent).len() == sessions - 1
    });
    assert_eq!(games(&agent), 2);
    assert_eq!(agent.live().today_active_ms, 0);
}

#[test]
fn deleting_a_running_session_is_refused() {
    let (_dir, mut world, mut agent) = setup();
    hades(&mut world, &mut agent);
    let open = open_session(&agent);
    assert_eq!(
        outcome(&mut agent, delete_session(open)),
        Outcome::Failed(ErrorCode::Invalid)
    );
    assert_eq!(
        outcome(&mut agent, delete_session(SessionId(404))),
        Outcome::Failed(ErrorCode::NotFound)
    );
}

#[test]
fn a_deleted_running_game_leaves_at_once_and_comes_back_whole_on_undo() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    // Du temps pas encore écrit : le prochain point de contrôle est à 60 s.
    play(&mut agent, &mut world, 20, |_| {});
    let before = agent.live().current.unwrap();

    let token = undo_of(outcome(&mut agent, delete_game(game))).token;
    assert!(agent.tick().wrote);
    let live = agent.live();
    // Plus le jeu en cours, ni dans le total : Stardew Valley n'a jamais eu
    // le premier plan.
    assert_eq!(name(&live), Some("Stardew Valley"));
    assert_eq!(live.today_active_ms, 0);

    assert_eq!(outcome(&mut agent, undo(&token)), DONE);
    play(&mut agent, &mut world, 30, |_| {});
    let current = agent.live().current.unwrap();
    // La même session, qui a continué.
    assert_eq!(
        (current.game_id, current.session_started_at),
        (game, START.0)
    );
    assert!(current.active_ms > before.active_ms);
    assert_eq!(rows(&agent).len(), 2);
    assert!(exists(&agent, game));
}

/// FR-026 : « Sa session en cours repart de zéro » ; le jeu est suivi de
/// nouveau, sans son passé.
#[test]
fn a_deleted_running_game_restarts_from_zero_after_the_deadline() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    let purged_at = world.clock().now().0 + UNDO_DELAY.as_millis() as i64;
    let token = undo_of(outcome(&mut agent, delete_game(game))).token;
    tick_until(&mut agent, &mut world, |agent| !exists(agent, game));

    play(&mut agent, &mut world, 20, |_| {});
    let current = agent.live().current.unwrap();
    assert_eq!(current.name, "Hades");
    assert_ne!(current.game_id, game);
    assert!(current.session_started_at >= purged_at, "{current:?}");
    assert!(current.active_ms <= 25_000, "{current:?}");
    // Rien de la session d'avant : celle de Stardew Valley et la nouvelle.
    let rows = rows(&agent);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter()
            .all(|&(started_at, _, _)| started_at == START.0 || started_at >= purged_at),
        "{rows:?}"
    );
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Invalid)
    );
}

/// La base ne sait plus lire les programmes au moment de la purge : l'agent
/// oublie quand même ceux qu'elle a supprimés, et le jeu repart de zéro dès
/// qu'elle les relit.
#[test]
fn a_deleted_running_game_restarts_even_if_programs_cannot_be_read_at_the_purge() {
    let (_dir, mut world, mut agent) = setup();
    let game = hades(&mut world, &mut agent);
    undo_of(outcome(&mut agent, delete_game(game)));
    agent.tick();
    let sql = agent.store.connection();
    sql.execute_batch("ALTER TABLE program DROP COLUMN decided_by_user")
        .unwrap();
    tick_until(&mut agent, &mut world, |agent| !exists(agent, game));
    let sql = agent.store.connection();
    sql.execute_batch(
        "ALTER TABLE program ADD COLUMN decided_by_user INTEGER NOT NULL DEFAULT 0
             CHECK (decided_by_user IN (0, 1))",
    )
    .unwrap();

    let restarted_at = world.clock().now().0;
    play(&mut agent, &mut world, 20, |_| {});
    let current = agent.live().current.unwrap();
    assert_eq!(current.name, "Hades");
    assert!(current.session_started_at >= restarted_at, "{current:?}");
}

#[test]
fn deleting_a_merged_or_missing_game_is_refused() {
    let (_dir, mut world, mut agent) = setup();
    let hades = hades(&mut world, &mut agent);
    let stardew = game_named(&agent, "Stardew Valley");
    assert_eq!(outcome(&mut agent, merge(hades, stardew)), DONE);
    assert_eq!(
        outcome(&mut agent, delete_game(hades)),
        Outcome::Failed(ErrorCode::Invalid)
    );
    assert_eq!(
        outcome(&mut agent, delete_game(GameId(404))),
        Outcome::Failed(ErrorCode::NotFound)
    );
}
