use gpui::{AppContext as _, Entity, TestAppContext};

use super::*;

fn area(cx: &mut TestAppContext) -> Entity<MessageArea> {
    cx.new(|_| MessageArea::new(true))
}

fn show(area: &Entity<MessageArea>, text: &'static str, cx: &mut TestAppContext) {
    area.update(cx, |area, cx| area.notice(&Notice::Show(text.into()), cx));
}

fn shown(area: &Entity<MessageArea>, cx: &mut TestAppContext) -> Option<String> {
    area.read_with(cx, |area, _| area.text().map(ToString::to_string))
}

fn wait(by: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

#[gpui::test]
fn the_message_leaves_after_eight_seconds(cx: &mut TestAppContext) {
    let area = area(cx);
    show(&area, "Un", cx);
    wait(SHOWN_FOR - Duration::from_millis(1), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    wait(Duration::from_millis(1), cx);
    assert_eq!(shown(&area, cx), None, "en sortie");
    wait(motion::FAST, cx);
    assert!(area.read_with(cx, |area, _| area.shown.is_none()));
}

#[gpui::test]
fn a_new_message_replaces_the_last_and_starts_over(cx: &mut TestAppContext) {
    let area = area(cx);
    show(&area, "Un", cx);
    wait(Duration::from_secs(5), cx);
    show(&area, "Deux", cx);
    wait(Duration::from_secs(5), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Deux"));
}

#[gpui::test]
fn the_delay_stops_while_the_window_is_inactive(cx: &mut TestAppContext) {
    let area = area(cx);
    show(&area, "Un", cx);
    wait(Duration::from_secs(5), cx);
    area.update(cx, |area, cx| area.set_window_active(false, cx));
    wait(Duration::from_secs(60), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    area.update(cx, |area, cx| area.set_window_active(true, cx));
    wait(Duration::from_secs(2), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"), "il restait 3 s");
    wait(Duration::from_secs(1), cx);
    assert_eq!(shown(&area, cx), None);
}

#[gpui::test]
fn the_delay_stops_under_the_pointer(cx: &mut TestAppContext) {
    let area = area(cx);
    show(&area, "Un", cx);
    area.update(cx, |area, cx| area.set_hovered(true, cx));
    wait(Duration::from_secs(60), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    area.update(cx, |area, cx| area.set_hovered(false, cx));
    wait(SHOWN_FOR, cx);
    assert_eq!(shown(&area, cx), None);
}

#[gpui::test]
fn only_the_same_message_is_withdrawn(cx: &mut TestAppContext) {
    let area = area(cx);
    show(&area, "Un", cx);
    area.update(cx, |area, cx| {
        area.notice(&Notice::Withdraw("Deux".into()), cx)
    });
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    area.update(cx, |area, cx| {
        area.notice(&Notice::Withdraw("Un".into()), cx)
    });
    assert_eq!(shown(&area, cx), None);
}
