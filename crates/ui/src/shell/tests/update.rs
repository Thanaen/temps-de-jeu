//! « Installer la version X » de la barre d'onglets (FR-038).

use super::*;

/// La fenêtre dont l'agent signale la version 0.2.0, téléchargée ou non.
fn open_with_update(cx: &mut TestAppContext, ready: bool) -> (Fixture, &mut VisualTestContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    let mut live = live(0, AutostartState::Enabled, SATURDAY_EVENING);
    live.update_available = Some("0.2.0".into());
    live.update_ready = ready;
    fixture.send(cx, FeedEvent::Live(live));
    (fixture, cx)
}

fn reach_button(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    tab_to(fixture, cx, 10, |shell| shell.update_focus.clone())
}

/// Pas encore téléchargée, la version n'est qu'un texte.
#[gpui::test]
fn a_version_not_downloaded_cannot_be_installed(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with_update(cx, false);
    assert!(!reach_button(&fixture, cx));
}

#[gpui::test]
fn the_button_asks_the_agent_once(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with_update(cx, true);
    assert!(reach_button(&fixture, cx), "Tab atteint le bouton");
    press(cx, "enter");
    press(cx, "enter");
    cx.run_until_parked();
    assert!(matches!(
        fixture.asked.lock().unwrap().as_slice(),
        [UiMessage::InstallUpdate { .. }]
    ));
    assert_eq!(message(&fixture, cx), None);
}

/// Refusée, la mise à jour le dit et le bouton revient.
#[gpui::test]
fn a_refusal_is_told_and_can_be_retried(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with_update(cx, true);
    *fixture.answer.lock().unwrap() = Ok(Outcome::Failed(ErrorCode::Invalid));
    assert!(reach_button(&fixture, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("La mise à jour n’a pas pu s’installer. La version actuelle continue de fonctionner.")
    );
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fixture.asked.lock().unwrap().len(), 2);
}
