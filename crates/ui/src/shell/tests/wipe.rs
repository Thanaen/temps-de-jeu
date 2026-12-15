//! « Effacer toutes les données » des Réglages (FR-026, T073) : la seule
//! fenêtre de confirmation de l'app.

use super::*;

fn open_settings(fixture: &Fixture, cx: &mut VisualTestContext) {
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::Settings, window, cx)
    });
    cx.run_until_parked();
}

fn focused(handle: &FocusHandle, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| handle.is_focused(window))
}

/// « Tout effacer… », « Annuler » et « Tout effacer ».
fn handles(fixture: &Fixture, cx: &mut VisualTestContext) -> [FocusHandle; 3] {
    fixture.shell.read_with(cx, |shell, cx| {
        let wiper = shell.settings.read(cx).wiper();
        let [cancel, confirm] = wiper.dialog_focus().clone();
        [wiper.button_focus().clone(), cancel, confirm]
    })
}

fn is_open(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    fixture
        .shell
        .read_with(cx, |shell, cx| shell.settings.read(cx).wiper().is_open())
}

/// Tab jusqu'à « Tout effacer… », au plus 20 fois.
fn reach_button(fixture: &Fixture, cx: &mut VisualTestContext) -> bool {
    let [button, ..] = handles(fixture, cx);
    for _ in 0..20 {
        cx.simulate_keystrokes("tab");
        if focused(&button, cx) {
            return true;
        }
    }
    false
}

/// Un jeu joué, les Réglages ouverts et la fenêtre de confirmation ouverte
/// au clavier.
fn open_dialog(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    assert!(reach_button(&fixture, cx), "Tab atteint « Tout effacer… »");
    press(cx, "enter");
    cx.run_until_parked();
    assert!(is_open(&fixture, cx));
    (fixture, cx)
}

fn games(fixture: &Fixture) -> i64 {
    fixture
        .store
        .connection()
        .query_row("SELECT COUNT(*) FROM game", [], |row| row.get(0))
        .unwrap()
}

#[gpui::test]
fn without_data_there_is_nothing_to_erase(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    open_settings(&fixture, cx);
    assert!(!reach_button(&fixture, cx));
    let button = cx.debug_bounds("settings-wipe").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(!is_open(&fixture, cx));
}

/// Le focus arrive sur « Annuler », Tab tourne entre les deux boutons, et
/// Échap rend le focus à « Tout effacer… » sans rien demander.
#[gpui::test]
fn the_dialog_keeps_the_focus_and_escape_cancels(cx: &mut TestAppContext) {
    let (fixture, cx) = open_dialog(cx);
    let [button, cancel, confirm] = handles(&fixture, cx);
    assert!(focused(&cancel, cx));
    cx.simulate_keystrokes("tab");
    assert!(focused(&confirm, cx));
    cx.simulate_keystrokes("tab");
    assert!(focused(&cancel, cx));
    cx.simulate_keystrokes("shift-tab");
    assert!(focused(&confirm, cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!is_open(&fixture, cx));
    assert!(focused(&button, cx));
    assert!(fixture.asked.lock().unwrap().is_empty());
    assert_eq!(games(&fixture), 1);
}

/// Un clic sur le voile annule ; un clic dans la fenêtre, non.
#[gpui::test]
fn a_click_on_the_veil_cancels(cx: &mut TestAppContext) {
    let (fixture, cx) = open_dialog(cx);
    let dialog = cx.debug_bounds("wipe-dialog").unwrap();
    cx.simulate_click(dialog.origin + point(px(12.), px(12.)), Modifiers::none());
    cx.run_until_parked();
    assert!(is_open(&fixture, cx));
    // Sur le voile, au-dessus des onglets : ils ne reçoivent pas le clic.
    cx.simulate_click(point(px(40.), px(20.)), Modifiers::none());
    cx.run_until_parked();
    assert!(!is_open(&fixture, cx));
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Settings));
    assert!(fixture.asked.lock().unwrap().is_empty());
}

#[gpui::test]
fn cancel_gives_the_focus_back(cx: &mut TestAppContext) {
    let (fixture, cx) = open_dialog(cx);
    let [button, ..] = handles(&fixture, cx);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(!is_open(&fixture, cx));
    assert!(focused(&button, cx));
    assert_eq!(games(&fixture), 1);
}

/// Après l'effacement, l'écran reste sur Réglages, le focus va au titre, un
/// message le dit, et il n'y a plus rien à effacer.
#[gpui::test]
fn confirming_erases_everything_and_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = open_dialog(cx);
    cx.simulate_keystrokes("tab");
    press(cx, "enter");
    cx.run_until_parked();
    assert!(!is_open(&fixture, cx));
    assert!(matches!(
        fixture.asked.lock().unwrap().as_slice(),
        [UiMessage::WipeAll { .. }]
    ));
    assert_eq!(games(&fixture), 0);
    assert_eq!(screen(&fixture, cx), Screen::Tab(Tab::Settings));
    let title = fixture.shell.read_with(cx, |shell, cx| {
        shell.settings.read(cx).title_focus().clone()
    });
    assert!(focused(&title, cx));
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("Toutes les données ont été effacées.")
    );
    // Rien à effacer : le bouton sort de l'ordre de tabulation.
    assert!(!reach_button(&fixture, cx));
}

/// Un refus le dit, et les données restent.
#[gpui::test]
fn a_refusal_says_nothing_was_erased(cx: &mut TestAppContext) {
    let (fixture, cx) = open_dialog(cx);
    *fixture.answer.lock().unwrap() = Ok(Outcome::Failed(ErrorCode::Internal));
    cx.simulate_keystrokes("tab");
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(games(&fixture), 1);
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("Rien n’a été effacé\u{a0}: la demande n’a pas pu être enregistrée.")
    );
    assert!(reach_button(&fixture, cx), "le bouton reste actif");
}

/// Ctrl+Z ne défait rien sous la fenêtre ouverte : le message reste.
#[gpui::test]
fn undo_does_not_reach_behind_the_dialog(cx: &mut TestAppContext) {
    let (fixture, cx) = open_dialog(cx);
    let offer = Notice::with_undo(Subject::Programs, "Écarté.", crate::message::UndoScope::One);
    fixture.shell.update(cx, |shell, cx| {
        shell
            .message
            .update(cx, |message, cx| message.notice(&offer, cx));
    });
    cx.simulate_keystrokes(UNDO_KEY);
    cx.run_until_parked();
    assert!(is_open(&fixture, cx));
    assert_eq!(message(&fixture, cx).as_deref(), Some("Écarté."));
}
