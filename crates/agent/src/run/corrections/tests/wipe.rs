//! T072 : « Tout effacer » vide la base sans retour possible, et le suivi
//! continue : un jeu en cours repart de zéro (FR-026).

use tdj_core::clock::Clock;
use tdj_core::protocol::{ErrorCode, Outcome, UiMessage};

use super::{game_named, games, hades, outcome, undo, undo_of};
use crate::run::tests::{play, rows, setup};

#[test]
fn a_wipe_restarts_running_games_from_zero_and_voids_pending_undos() {
    let (_dir, mut world, mut agent) = setup();
    hades(&mut world, &mut agent);
    play(&mut agent, &mut world, 20, |_| {});
    let stardew = game_named(&agent, "Stardew Valley");
    let deleted = UiMessage::DeleteGame {
        request_id: 20,
        game_id: stardew,
    };
    let token = undo_of(outcome(&mut agent, deleted)).token;
    let wiped_at = world.clock().now().0;

    assert_eq!(agent.wipe_all(), Outcome::Done { undo: None });
    assert_eq!(games(&agent), 0);
    assert!(agent.tick().wrote, "les écrans relisent la base");

    play(&mut agent, &mut world, 20, |_| {});
    let live = agent.live();
    let current = live.current.as_ref().unwrap();
    assert_eq!(current.name, "Hades");
    assert!(current.session_started_at >= wiped_at, "{current:?}");
    assert!(current.active_ms <= 25_000, "{current:?}");
    assert_eq!(live.today_active_ms, current.active_ms);
    // Les deux jeux, détectés de nouveau, sans rien d'avant.
    let rows = rows(&agent);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter()
            .all(|&(started_at, _, _)| started_at >= wiped_at),
        "{rows:?}"
    );
    assert_eq!(
        outcome(&mut agent, undo(&token)),
        Outcome::Failed(ErrorCode::Invalid)
    );
}
