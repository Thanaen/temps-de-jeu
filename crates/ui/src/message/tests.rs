use std::cell::RefCell;
use std::rc::Rc;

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
    area.update(cx, |area, cx| area.notice(&Notice::show(SUBJECT, text), cx));
}

/// Un message des programmes, avec son bouton « Annuler ».
fn offer(area: &Entity<MessageArea>, text: &'static str, cx: &mut VisualTestContext) {
    let notice = Notice::with_undo(Subject::Programs, text, UndoScope::One);
    area.update(cx, |area, cx| area.notice(&notice, cx));
}

/// Un message des programmes, sans bouton.
fn tell(area: &Entity<MessageArea>, text: &'static str, cx: &mut VisualTestContext) {
    let notice = Notice::show(Subject::Programs, text);
    area.update(cx, |area, cx| area.notice(&notice, cx));
}

/// Ce que la zone dit à la coquille, dans l'ordre.
fn events(
    area: &Entity<MessageArea>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<MessageEvent>>> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&events);
    cx.update(|_, cx| {
        cx.subscribe(area, move |_, event: &MessageEvent, _| {
            sink.borrow_mut().push(*event);
        })
        .detach();
    });
    events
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

#[gpui::test]
fn undo_reports_to_the_subject_and_the_message_leaves(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    let events = events(&area, cx);
    // Sans bouton, rien à défaire.
    show(&area, "Un", cx);
    area.update(cx, |area, cx| area.undo(cx));
    cx.run_until_parked();
    assert!(events.borrow().is_empty());
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    offer(&area, "Deux", cx);
    area.update(cx, |area, cx| area.undo(cx));
    cx.run_until_parked();
    assert_eq!(shown(&area, cx), None);
    // Déjà parti : rien de plus.
    area.update(cx, |area, cx| area.undo(cx));
    cx.run_until_parked();
    assert_eq!(
        *events.borrow(),
        [
            MessageEvent::Ended(SUBJECT),
            MessageEvent::Undo(Subject::Programs),
        ]
    );
}

/// Un message d'un autre sujet ne fait pas perdre une annulation encore
/// possible : il attend que le message qui défait s'en aille.
#[gpui::test]
fn a_message_of_another_subject_waits_for_the_undo_message(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    let events = events(&area, cx);
    offer(&area, "Un", cx);
    wait(Duration::from_secs(5), cx);
    show(&area, "Deux", cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    assert!(events.borrow().is_empty());
    area.update(cx, |area, cx| area.undo(cx));
    cx.run_until_parked();
    wait(motion::FAST, cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Deux"));
    wait(SHOWN_FOR - Duration::from_millis(1), cx);
    assert_eq!(
        shown(&area, cx).as_deref(),
        Some("Deux"),
        "son délai entier"
    );
}

/// Retiré pendant qu'il attend, le message ne se montre pas.
#[gpui::test]
fn a_waiting_message_can_be_withdrawn(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    offer(&area, "Un", cx);
    show(&area, "Deux", cx);
    area.update(cx, |area, cx| area.notice(&Notice::Withdraw(SUBJECT), cx));
    wait(SHOWN_FOR + motion::FAST, cx);
    assert_eq!(shown(&area, cx), None);
}

/// Un message arrivé pendant la sortie du message qui défait passe après
/// celui qui l'attendait déjà : chacun son tour, dans l'ordre d'arrivée.
#[gpui::test]
fn a_message_arriving_during_the_exit_waits_its_turn(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    offer(&area, "Un", cx);
    show(&area, "Deux", cx);
    area.update(cx, |area, cx| area.undo(cx));
    tell(&area, "Trois", cx);
    cx.run_until_parked();
    assert_eq!(shown(&area, cx), None, "en sortie");
    wait(motion::FAST, cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Deux"));
    wait(SHOWN_FOR + motion::FAST, cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Trois"));
}

/// Un message montré retire celui de son sujet qui attendait : un message
/// plus ancien ne suit jamais un plus récent.
#[gpui::test]
fn a_shown_message_drops_the_older_one_of_its_subject_waiting(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    offer(&area, "Un", cx);
    show(&area, "Deux", cx);
    area.update(cx, |area, cx| area.undo(cx));
    tell(&area, "Trois", cx);
    offer(&area, "Quatre", cx);
    cx.run_until_parked();
    assert_eq!(shown(&area, cx).as_deref(), Some("Quatre"));
    area.update(cx, |area, cx| area.undo(cx));
    wait(motion::FAST, cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Deux"));
    wait(SHOWN_FOR + motion::FAST, cx);
    assert_eq!(shown(&area, cx), None);
}

/// Une nouvelle action du même sujet met le message à jour et le délai
/// repart, sans dire que le message précédent est fini.
#[gpui::test]
fn a_message_of_the_same_subject_starts_over_without_ending(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    let events = events(&area, cx);
    offer(&area, "Un", cx);
    wait(Duration::from_secs(5), cx);
    offer(&area, "Deux", cx);
    wait(Duration::from_secs(5), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Deux"));
    assert!(events.borrow().is_empty());
    wait(Duration::from_secs(3), cx);
    assert_eq!(shown(&area, cx), None);
    assert_eq!(*events.borrow(), [MessageEvent::Ended(Subject::Programs)]);
}

#[gpui::test]
fn the_delay_stops_while_the_button_has_focus(cx: &mut TestAppContext) {
    // Dessiné, cette fois : le focus ne tient que sur un bouton affiché.
    cx.update(|cx| {
        cx.set_global(Appearance::dark());
        cx.set_global(I18n::new(tdj_core::format::Lang::Fr));
        cx.set_global(Env {
            lang: tdj_core::format::Lang::Fr,
            first_weekday: tdj_core::platform::Weekday::Monday,
            hour_cycle: tdj_core::platform::HourCycle::H24,
            reduce_motion: false,
        });
    });
    let (area, cx) = cx.add_window_view(MessageArea::new);
    cx.update(|window, _| window.activate_window());
    offer(&area, "Un", cx);
    cx.run_until_parked();
    let events = events(&area, cx);
    let button = area.read_with(cx, |area, _| area.button_focus().clone());
    cx.update(|window, cx| window.focus(&button, cx));
    cx.run_until_parked();
    wait(Duration::from_secs(60), cx);
    assert_eq!(shown(&area, cx).as_deref(), Some("Un"));
    // Un nouveau message du même sujet garde le bouton, et le focus.
    offer(&area, "Deux", cx);
    cx.run_until_parked();
    assert!(cx.update(|window, _| button.is_focused(window)));
    assert!(events.borrow().is_empty());
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    wait(SHOWN_FOR, cx);
    assert_eq!(shown(&area, cx), None);
}

/// « Tout effacer » : son message prend la place de celui qui défait, et de
/// ceux qui attendaient ; l'écran du message remplacé l'apprend.
#[gpui::test]
fn a_superseding_message_drops_the_undo_and_the_waiting_ones(cx: &mut TestAppContext) {
    let (area, cx) = area(cx);
    let events = events(&area, cx);
    offer(&area, "Un", cx);
    show(&area, "Deux", cx);
    let wiped = Notice::Supersede {
        subject: Subject::Wipe,
        text: "Effacé".into(),
    };
    area.update(cx, |area, cx| area.notice(&wiped, cx));
    assert_eq!(shown(&area, cx).as_deref(), Some("Effacé"));
    assert_eq!(
        *events.borrow(),
        [
            MessageEvent::Superseded(Subject::Programs),
            MessageEvent::Superseded(SUBJECT),
        ]
    );
    assert!(!area.read_with(cx, |area, _| area.shows_button()));
    wait(SHOWN_FOR + motion::FAST, cx);
    assert_eq!(shown(&area, cx), None, "« Deux » n'attendait plus");
}
