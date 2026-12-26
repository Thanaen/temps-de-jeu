use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use tdj_core::model::ProgramState;

use super::super::unrecognized::Decision;
use super::*;
use crate::i18n::I18n;
use crate::screens::testing::{
    Answer, Fixture, dismissed_for_good, frame_timings, played, press, redraw, setting, wait,
    without_fsync,
};
use crate::theme::motion;

/// La fenêtre, active, ouverte sur l'écran des programmes écartés. Trois
/// programmes y sont, écartés pour de bon, le délai d'annulation passé :
/// obs64.exe, TerraNova.x86_64 et Discord.exe, entrés dans cet ordre.
fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    open_with(cx, &["obs64.exe", "TerraNova.x86_64", "Discord.exe"])
}

fn open_with<'a>(
    cx: &'a mut TestAppContext,
    dismissed: &[&str],
) -> (Fixture, &'a mut VisualTestContext) {
    Fixture::open(cx, Screen::Dismissed, |store| {
        dismissed_for_good(store, dismissed);
    })
}

/// Ce que les tests lisent et font sur cet écran.
trait OnScreen {
    fn shown(&self, cx: &mut VisualTestContext) -> Vec<String>;
    fn button(&self, cx: &mut VisualTestContext, name: &str) -> FocusHandle;
    fn back(&self, cx: &mut VisualTestContext) -> FocusHandle;
    /// Amène le focus sur « Proposer de nouveau » d'une ligne, puis Espace.
    fn restore(&self, cx: &mut VisualTestContext, name: &str);
    /// Ce que dit le contrôle du réglage « Programmes écartés ».
    fn settings_label(&self, cx: &mut VisualTestContext) -> String;
    /// Amène le focus sur le lien de retour, puis Entrée.
    fn leave(&self, cx: &mut VisualTestContext);
}

impl OnScreen for Fixture {
    fn shown(&self, cx: &mut VisualTestContext) -> Vec<String> {
        let screen = self.dismissed(cx);
        screen.read_with(cx, |screen, _| screen.shown_for_test())
    }

    fn button(&self, cx: &mut VisualTestContext, name: &str) -> FocusHandle {
        let screen = self.dismissed(cx);
        screen
            .read_with(cx, |screen, _| screen.button_for_test(name))
            .unwrap_or_else(|| panic!("pas de ligne {name}"))
    }

    fn back(&self, cx: &mut VisualTestContext) -> FocusHandle {
        let screen = self.dismissed(cx);
        screen.read_with(cx, |screen, _| screen.back_focus().clone())
    }

    fn restore(&self, cx: &mut VisualTestContext, name: &str) {
        let button = self.button(cx, name);
        self.press_button(cx, &button);
    }

    fn settings_label(&self, cx: &mut VisualTestContext) -> String {
        self.shell.read_with(cx, |shell, cx| {
            shell
                .settings()
                .read(cx)
                .dismissed_for_test(cx.global::<I18n>())
        })
    }

    fn leave(&self, cx: &mut VisualTestContext) {
        let back = self.back(cx);
        cx.update(|window, cx| window.focus(&back, cx));
        press(cx, "enter");
        cx.run_until_parked();
    }
}

const DISCORD: &str = "Discord.exe";
const OBS: &str = "obs64.exe";
const TERRA: &str = "TerraNova.x86_64";

fn restored_text(name: &str) -> String {
    format!("{name} sera de nouveau proposé à son prochain lancement.")
}

fn refused_text(name: &str) -> String {
    format!("{name} est resté écarté\u{a0}: la demande n’a pas pu être enregistrée.")
}

#[gpui::test]
fn the_dismissed_programs_are_listed_by_name(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS, TERRA]);
    assert_eq!(fixture.screen_shown(cx).tab(), Tab::Settings);
}

/// Un double clic sur « Proposer de nouveau » ne propose que le programme
/// visé : la ligne suivante, venue sous le pointeur, reste.
#[gpui::test]
fn a_double_click_suggests_only_one_program(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    redraw(cx);
    let at = fixture.double_click(cx, "program-restore", OBS);
    let asked = fixture.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let under = cx.debug_bounds(fixture.selector("program-restore", TERRA));
    assert!(
        under.is_some_and(|bounds| bounds.contains(&at)),
        "{TERRA} est venu sous le pointeur"
    );
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
}

/// Le réglage compte les programmes écartés ; son lien, au clavier, ouvre
/// la liste avec le focus sur le lien de retour, d'où Tab mène à la
/// première ligne ; le lien de retour ramène le focus sur le lien.
#[gpui::test]
fn the_settings_item_counts_them_and_opens_the_list(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.open_screen(cx, Screen::Tab(Tab::Settings));
    assert_eq!(fixture.settings_label(cx), "3\u{a0}programmes");
    let link = fixture.shell.read_with(cx, |shell, cx| {
        shell.settings().read(cx).dismissed_focus().clone()
    });
    cx.update(|window, cx| window.focus(&link, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fixture.screen_shown(cx), Screen::Dismissed);
    let back = fixture.back(cx);
    assert!(fixture.focused(cx, &back), "le focus est au lien de retour");
    press(cx, "tab");
    let first = fixture.button(cx, DISCORD);
    assert!(fixture.focused(cx, &first), "Tab mène à la première ligne");

    fixture.leave(cx);
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Settings));
    assert!(fixture.focused(cx, &link), "le focus revient sur le lien");
}

#[gpui::test]
fn suggest_again_takes_the_row_away_and_says_when_it_comes_back(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let obs = fixture.id(OBS);
    fixture.restore(cx, OBS);
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::RestoreDismissed { program_id, .. }] if *program_id == obs
    ));
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    assert_eq!(fixture.message(cx), Some(restored_text(OBS)));
    // Rien ne se défait : le programme attend son prochain lancement parmi
    // les non reconnus, sans y paraître encore.
    assert_eq!(fixture.message_button(cx), None);
    assert_eq!(
        fixture
            .store
            .program(&format!("/jeux/{OBS}"))
            .unwrap()
            .map(|p| p.state),
        Some(ProgramState::Unrecognized)
    );
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 0);
    // Le focus passe à la ligne suivante.
    let next = fixture.button(cx, TERRA);
    assert!(fixture.focused(cx, &next));
    cx.simulate_keystrokes(crate::shell::UNDO_KEY);
    cx.run_until_parked();
    assert_eq!(fixture.asked().len(), 1, "Ctrl+Z n'envoie rien");
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    fixture.open_screen(cx, Screen::Tab(Tab::Settings));
    assert_eq!(fixture.settings_label(cx), "2\u{a0}programmes");
}

/// La dernière ligne partie, le focus revient à la précédente ; la liste
/// vidée, au lien de retour, et la phrase de la liste vide prend sa place.
#[gpui::test]
fn the_focus_follows_the_list_down_to_the_back_link(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.restore(cx, TERRA);
    let previous = fixture.button(cx, OBS);
    assert!(fixture.focused(cx, &previous));
    fixture.restore(cx, OBS);
    fixture.restore(cx, DISCORD);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    let back = fixture.back(cx);
    assert!(fixture.focused(cx, &back));
    assert_eq!(fixture.message(cx), Some(restored_text(DISCORD)));
}

/// La liste vidée, le lien de retour mène aux Réglages, qui disent
/// « Aucun » : le lien parti, le focus va au titre, et Tab repart de lui.
#[gpui::test]
fn back_from_an_emptied_list_the_focus_goes_to_the_settings_title(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    for name in [DISCORD, OBS, TERRA] {
        fixture.restore(cx, name);
    }
    fixture.leave(cx);
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Settings));
    assert_eq!(fixture.settings_label(cx), "Aucun");
    let (title, internet) = fixture.shell.read_with(cx, |shell, cx| {
        let settings = shell.settings().read(cx);
        (
            settings.title_focus().clone(),
            settings.internet_focus().clone(),
        )
    });
    assert!(fixture.focused(cx, &title), "le focus est au titre");
    press(cx, "tab");
    assert!(fixture.focused(cx, &internet), "Tab repart du titre");
}

/// La liste se vide après le retour, le focus sur son lien (une demande
/// écrite après le départ de l'écran) : le focus passe au titre.
#[gpui::test]
fn emptied_after_the_return_the_focus_goes_to_the_settings_title(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    for name in [DISCORD, OBS] {
        fixture.restore(cx, name);
    }
    fixture.leave(cx);
    let (link, title) = fixture.shell.read_with(cx, |shell, cx| {
        let settings = shell.settings().read(cx);
        (
            settings.dismissed_focus().clone(),
            settings.title_focus().clone(),
        )
    });
    assert!(fixture.focused(cx, &link), "le focus est sur le lien");
    let terra = fixture.id(TERRA);
    fixture.store.restore_dismissed(terra).unwrap();
    fixture.data_changed(cx);
    assert_eq!(fixture.settings_label(cx), "Aucun");
    assert!(fixture.focused(cx, &title), "le focus est au titre");
}

fn refused(answer: Answer, cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(answer);
    fixture.restore(cx, OBS);
    assert_eq!(
        fixture.shown(cx),
        [DISCORD, OBS, TERRA],
        "la base n'a pas changé"
    );
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    assert_eq!(fixture.message_button(cx), None);
}

#[gpui::test]
fn a_refused_request_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Refuse, cx);
}

#[gpui::test]
fn a_request_without_answer_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Silent, cx);
}

/// Restée sans réponse, la demande peut être écrite plus tard : l'agent le
/// dit en publiant, la ligne part et le message ne dit plus vrai.
#[gpui::test]
fn a_late_write_withdraws_the_refusal(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    fixture.answer(Answer::Silent);
    fixture.restore(cx, OBS);
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    let obs = fixture.id(OBS);
    fixture.store.restore_dismissed(obs).unwrap();
    fixture.data_changed(cx);
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    assert_eq!(fixture.message(cx), None);
}

/// Un refus se dit jusqu'au bout : la confirmation qui suit attend qu'il
/// s'en aille.
#[gpui::test]
fn a_confirmation_waits_for_a_refusal(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, OBS);
    fixture.answer(Answer::Apply);
    fixture.restore(cx, TERRA);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS]);
    assert_eq!(
        fixture.told_during(Duration::from_secs(20), cx),
        [refused_text(OBS), restored_text(TERRA)]
    );
}

/// Deux refus et une confirmation entre eux : les refus se disent dans
/// l'ordre, la confirmation après eux.
#[gpui::test]
fn a_confirmation_waits_for_every_refusal(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, OBS);
    fixture.answer(Answer::Apply);
    fixture.restore(cx, TERRA);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, DISCORD);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS]);
    assert_eq!(
        fixture.told_during(Duration::from_secs(30), cx),
        [
            refused_text(OBS),
            refused_text(DISCORD),
            restored_text(TERRA)
        ]
    );
}

/// Le même refus, redit pendant qu'il est affiché : il ne se redit pas, et
/// part à son heure.
#[gpui::test]
fn the_same_refusal_is_not_told_twice(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, OBS);
    wait(Duration::from_secs(4), cx);
    fixture.restore(cx, OBS);
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    wait(
        motion::UNDO_DELAY - Duration::from_secs(4) + motion::FAST,
        cx,
    );
    assert_eq!(fixture.message(cx), None);
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx), None, "il ne revient pas");
}

/// Un écart encore annulable, demandé depuis les programmes non reconnus :
/// son message garde « Annuler », et celui de « Proposer de nouveau » le
/// suit. L'écart, dans son délai, n'est pas encore dans la liste.
#[gpui::test]
fn the_message_waits_for_an_undo_still_offered(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    played(&fixture.store, "zeta.exe", &[("2026-12-04", 10)]);
    fixture.data_changed(cx);
    fixture.open_screen(cx, Screen::Unrecognized);
    let not_a_game = fixture.unrecognized(cx).read_with(cx, |screen, _| {
        screen
            .button_for_test("zeta.exe", Decision::NotGame)
            .unwrap()
    });
    fixture.press_button(cx, &not_a_game);
    let dismissed = "zeta.exe ne sera plus proposé. Temps observé effacé.";
    assert_eq!(fixture.message(cx).as_deref(), Some(dismissed));

    fixture.open_screen(cx, Screen::Dismissed);
    assert_eq!(fixture.shown(cx), [DISCORD, OBS, TERRA]);
    fixture.restore(cx, OBS);
    assert_eq!(fixture.message(cx).as_deref(), Some(dismissed));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    // Le délai passé, le message qui défait s'en va, puis celui qui
    // attendait vient.
    wait(motion::UNDO_DELAY + motion::FAST, cx);
    assert_eq!(fixture.message(cx), Some(restored_text(OBS)));
}

/// Un refus, puis le même programme proposé de nouveau, cette fois avec
/// succès : le refus ne dit plus vrai, il se retire et la confirmation se
/// dit aussitôt.
#[gpui::test]
fn a_refusal_no_longer_true_gives_way(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.restore(cx, OBS);
    fixture.answer(Answer::Apply);
    fixture.late("restore_dismissed", Duration::from_secs(2));
    fixture.restore(cx, OBS);
    assert_eq!(fixture.shown(cx), [DISCORD, TERRA]);
    assert_eq!(fixture.message(cx), Some(refused_text(OBS)));
    wait(Duration::from_secs(2), cx);
    assert_eq!(fixture.message(cx), Some(restored_text(OBS)));
}

/// Le bouton « Proposer de nouveau » de `name` est-il tout entier dans la
/// zone qui défile, telle qu'elle vient d'être dessinée ?
fn in_view(fixture: &Fixture, cx: &mut VisualTestContext, name: &str) -> bool {
    let selector = fixture.selector("program-restore", name);
    let area = cx
        .debug_bounds("screen-dismissed")
        .expect("la zone est dessinée");
    let button = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{name} n'est pas dessiné"));
    area.top() <= button.top() && button.bottom() <= area.bottom()
}

/// 137 programmes : l'en-tête reste, seules les lignes défilent, et la zone
/// suit le focus jusqu'à la dernière ligne.
#[gpui::test]
fn a_long_list_follows_the_focus(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..137).map(|n| format!("programme-{n:03}.exe")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (fixture, cx) = open_with(cx, &names);
    redraw(cx);
    assert!(in_view(&fixture, cx, "programme-000.exe"));
    assert!(!in_view(&fixture, cx, "programme-136.exe"));
    let last = fixture.button(cx, "programme-136.exe");
    cx.update(|window, cx| window.focus(&last, cx));
    redraw(cx);
    redraw(cx);
    assert!(in_view(&fixture, cx, "programme-136.exe"));
    // Proposé de nouveau, il laisse le focus à la précédente, visible.
    fixture.restore(cx, "programme-136.exe");
    redraw(cx);
    let previous = fixture.button(cx, "programme-135.exe");
    assert!(fixture.focused(cx, &previous));
    assert!(in_view(&fixture, cx, "programme-135.exe"));
}

/// Le coût d'une image selon la longueur de la liste
/// (docs/perf/non-reconnus.md). Ignoré par défaut :
/// `cargo test --release -p tdj-ui --lib bench_dismissed -- --ignored --nocapture`.
/// `TDJ_BENCH_PROGRAMS` (200) et `TDJ_BENCH_FRAMES` (30) règlent la taille.
#[gpui::test]
#[ignore = "banc"]
fn bench_dismissed(cx: &mut TestAppContext) {
    let programs = setting("TDJ_BENCH_PROGRAMS", 200);
    let frames = setting("TDJ_BENCH_FRAMES", 30);
    let names: Vec<String> = (0..programs).map(|i| format!("outil-{i:04}.exe")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (fixture, cx) = Fixture::open(cx, Screen::Dismissed, |store| {
        without_fsync(store);
        dismissed_for_good(store, &names);
    });
    assert_eq!(fixture.shown(cx).len(), programs);
    println!(
        "{programs} programmes écartés, une image : {}",
        frame_timings(frames, cx)
    );
}
