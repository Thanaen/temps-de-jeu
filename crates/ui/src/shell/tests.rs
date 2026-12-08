use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use tdj_core::format::Lang;
use tdj_core::platform::Weekday;

use super::*;
use crate::Env;

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::install(
            cx,
            Env {
                lang: Lang::Fr,
                first_weekday: Weekday::Monday,
                reduce_motion: false,
            },
            std::sync::mpsc::channel().1,
            None,
        );
    });
    cx.add_window_view(Shell::new)
}

/// Une vraie frappe : touche enfoncée, puis relâchée. `simulate_keystrokes`
/// n'envoie que l'enfoncement, or Entrée et Espace agissent au relâchement.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).expect("touche valide");
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

fn focused_tab(shell: &gpui::Entity<Shell>, cx: &mut VisualTestContext) -> Option<Tab> {
    let handles = shell.read_with(cx, |shell, _| shell.tab_focus.clone());
    cx.update(|window, _| {
        Tab::ALL
            .into_iter()
            .find(|tab| handles[tab.index()].is_focused(window))
    })
}

#[gpui::test]
fn the_app_opens_on_the_home_tab(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert_eq!(shell.read_with(cx, |shell, _| shell.tab()), Tab::Home);
}

#[gpui::test]
fn tab_works_from_the_first_frame_without_a_click(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    assert_eq!(focused_tab(&shell, cx), None);
    cx.simulate_keystrokes("tab");
    assert_eq!(focused_tab(&shell, cx), Some(Tab::Home));
    cx.simulate_keystrokes("tab");
    assert_eq!(focused_tab(&shell, cx), Some(Tab::History));
    cx.simulate_keystrokes("shift-tab shift-tab");
    // Avant le premier onglet, le focus quitte la barre : il revient à la fin.
    assert_eq!(focused_tab(&shell, cx), Some(Tab::Settings));
}

#[gpui::test]
fn enter_and_space_open_the_focused_tab(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let tab = |cx: &mut VisualTestContext| shell.read_with(cx, |shell, _| shell.tab());
    cx.simulate_keystrokes("tab tab");
    press(cx, "enter");
    assert_eq!(tab(cx), Tab::History);
    cx.simulate_keystrokes("tab");
    press(cx, "space");
    assert_eq!(tab(cx), Tab::Games);
    cx.simulate_keystrokes("tab");
    press(cx, "enter");
    assert_eq!(tab(cx), Tab::Settings);
    cx.simulate_keystrokes("shift-tab shift-tab");
    press(cx, "enter");
    assert_eq!(tab(cx), Tab::History);
}

#[gpui::test]
fn a_new_tab_opens_scrolled_to_the_top(cx: &mut TestAppContext) {
    let (shell, cx) = open(cx);
    let offset = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| shell.screens[Tab::Games.index()].scroll_y())
    };
    shell.update(cx, |shell, _| {
        shell.screens[Tab::Games.index()].scroll_to(px(-120.));
    });
    assert_eq!(offset(cx), px(-120.));
    shell.update(cx, |shell, cx| shell.select(Tab::Games, cx));
    assert_eq!(offset(cx), px(0.));
}
