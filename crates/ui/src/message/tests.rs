use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::*;

const SHOWN_FOR: Duration = motion::UNDO_DELAY;
const SUBJECT: Subject = Subject::InternetAccess;

/// Une fenêtre active : la fenêtre de test ne l'est pas d'elle-même.
fn area(cx: &mut TestAppContext) -> (Entity<MessageArea>, &mut VisualTestContext) {
    let cx = cx.add_empty_window();
    let area = cx.update(|window, cx| cx.new(|cx| MessageArea::new(window, cx)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (area, cx)
}

fn show(area: &Entity<MessageArea>, text: &'static str, cx: &mut VisualTestContext) {
    area.update(cx, |area, cx| {
        area.notice(&Notice::Show(SUBJECT, text.into()), cx)
    });
}

fn shown(area: &Entity<MessageArea>, cx: &mut VisualTestContext) -> Option<String> {
    area.read_with(cx, |area, _| area.text().map(ToString::to_string))
}

fn wait(by: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

#[gpui::test]
fn the_message_leaves_after_eight_seconds(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    show(&area, "Un", cx);
    wait(SHOWN_FOR - Duration::from_millis(1), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    wait(Duration::from_millis(1), cx);
    assert_eq!(shown(&area, cx), None, "en sortie");
}

#[gpui::test]
fn a_new_message_replaces_the_last_and_starts_over(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    show(&area, "Un", cx);
    wait(Duration::from_secs(5), cx);
    show(&area, "Deux", cx);
    wait(Duration::from_secs(5), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Deux"));
}

#[gpui::test]
fn the_delay_stops_while_the_window_is_inactive(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    show(&area, "Un", cx);
    wait(Duration::from_secs(5), cx);
    cx.deactivate_window();
    cx.run_until_parked();
    wait(Duration::from_secs(60), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    cx.update(|window, _| window.activate_window());
    wait(Duration::from_secs(2), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"), "il restait 3 s");
    wait(Duration::from_secs(1), cx);
    assert_eq!(shown(&area, cx), None);
}

#[gpui::test]
fn the_delay_stops_under_the_pointer(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    show(&area, "Un", cx);
    area.update(cx, |area, cx| area.set_hovered(true, cx));
    wait(Duration::from_secs(60), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    area.update(cx, |area, cx| area.set_hovered(false, cx));
    wait(SHOWN_FOR, cx);
    assert_eq!(shown(&area, cx), None);
}

/// Retiré sous le pointeur, le message ne dira jamais que le pointeur est
/// sorti : le suivant part quand même au bout de 8 secondes.
#[gpui::test]
fn a_message_withdrawn_under_the_pointer_does_not_hold_the_next(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    show(&area, "Un", cx);
    area.update(cx, |area, cx| area.set_hovered(true, cx));
    area.update(cx, |area, cx| area.notice(&Notice::Withdraw(SUBJECT), cx));
    assert_eq!(shown(&area, cx), None);
    wait(motion::FAST, cx);
    show(&area, "Deux", cx);
    wait(SHOWN_FOR, cx);
    assert_eq!(shown(&area, cx), None);
}
