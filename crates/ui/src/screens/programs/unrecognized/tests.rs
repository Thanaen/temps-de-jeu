use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use tdj_core::protocol::NotGameTarget;

use super::*;
use crate::screens::testing::{
    Answer, Fixture, frame_timings, played, press, redraw, setting, wait, without_fsync,
};
use crate::theme::motion;

/// La fenêtre, active, ouverte sur l'écran des programmes non reconnus.
/// Deux programmes attendent, ceux des maquettes : TerraNova.x86_64, vu
/// 4 fois depuis le 28 novembre pour 3 h 20, et blender.exe, vu 2 fois
/// depuis le 1er décembre pour 1 h 35. blender.exe entre le premier dans
/// la base : la liste suit la première session, pas l'ordre d'entrée.
fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    Fixture::open(cx, Screen::Unrecognized, |store| {
        played(
            store,
            "blender.exe",
            &[("2026-12-01", 60), ("2026-12-03", 35)],
        );
        played(store, "TerraNova.x86_64", &[("2026-11-28", 50); 4]);
    })
}

/// Ce que les tests lisent et font sur cet écran.
trait OnScreen {
    fn shown(&self, cx: &mut VisualTestContext) -> Vec<String>;
    fn button(&self, cx: &mut VisualTestContext, name: &str, decision: Decision) -> FocusHandle;
    fn back(&self, cx: &mut VisualTestContext) -> FocusHandle;
    /// Amène le focus sur un bouton d'une ligne, puis Espace.
    fn decide(&self, cx: &mut VisualTestContext, name: &str, decision: Decision);
}

impl OnScreen for Fixture {
    fn shown(&self, cx: &mut VisualTestContext) -> Vec<String> {
        let screen = self.unrecognized(cx);
        screen.read_with(cx, |screen, _| screen.shown_for_test())
    }

    fn button(&self, cx: &mut VisualTestContext, name: &str, decision: Decision) -> FocusHandle {
        let screen = self.unrecognized(cx);
        screen
            .read_with(cx, |screen, _| screen.button_for_test(name, decision))
            .unwrap_or_else(|| panic!("pas de ligne {name}"))
    }

    fn back(&self, cx: &mut VisualTestContext) -> FocusHandle {
        let screen = self.unrecognized(cx);
        screen.read_with(cx, |screen, _| screen.back_focus().clone())
    }

    fn decide(&self, cx: &mut VisualTestContext, name: &str, decision: Decision) {
        let button = self.button(cx, name, decision);
        self.press_button(cx, &button);
    }
}

const BOTH: [&str; 2] = ["TerraNova.x86_64", "blender.exe"];
const TERRA: &str = "TerraNova.x86_64";
const BLENDER: &str = "blender.exe";
const TERRA_DISMISSED: &str = "TerraNova.x86_64 ne sera plus proposé. Temps observé effacé.";
const BLENDER_DISMISSED: &str = "blender.exe ne sera plus proposé. Temps observé effacé.";
const BLENDER_GAME: &str =
    "blender.exe est maintenant un jeu. Temps observé ajouté aux statistiques.";

fn refused_text(name: &str) -> String {
    format!("{name} est resté dans la liste\u{a0}: la décision n’a pas pu être enregistrée.")
}

fn still_dismissed_text(name: &str) -> String {
    format!("{name} est resté écarté\u{a0}: l’annulation n’a pas abouti.")
}

#[gpui::test]
fn the_programs_are_listed_from_the_first_seen(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    assert_eq!(fixture.shown(cx), BOTH);
}

#[gpui::test]
fn not_a_game_takes_the_row_away_and_offers_to_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::MarkNotGame { .. }]
    ));
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    // Le focus passe à la ligne suivante, sur le même bouton.
    let next = fixture.button(cx, BLENDER, Decision::NotGame);
    assert!(fixture.focused(cx, &next));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 1);
}

#[gpui::test]
fn the_undo_button_brings_the_program_back_and_takes_the_focus_to_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.press_message_button(cx);
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::Undo { undo_token, .. }) if undo_token == "u-1"
    ));
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    let back = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &back));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
}

#[gpui::test]
fn ctrl_z_undoes_only_while_the_message_is_shown(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    // Le focus avait suivi le retrait : il revient sur la ligne rendue.
    let back = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &back));

    fixture.decide(cx, BLENDER, Decision::NotGame);
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx), None, "le délai est passé");
    let asked = fixture.asked().len();
    fixture.ctrl_z(cx);
    assert_eq!(fixture.asked().len(), asked, "plus rien à défaire");
    assert_eq!(fixture.shown(cx), [TERRA]);
}

/// Deux écarts dans le délai : le message dit les deux et les défait
/// ensemble.
#[gpui::test]
fn undo_all_takes_back_every_dismissal_in_the_delay(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    // La dernière ligne partie, le focus revient à la précédente.
    let previous = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &previous));
    wait(Duration::from_secs(2), cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    // La liste vidée, le focus va au lien de retour.
    let back = fixture.back(cx);
    assert!(fixture.focused(cx, &back));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("2\u{a0}programmes ne seront plus proposés. Temps observé effacé.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    wait(Duration::from_secs(5), cx);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
    // Le focus était au lien de retour : il va à la première ligne rendue.
    let first = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &first));
}

/// Chaque jeton échoit huit secondes après son écart, même si le message,
/// reparti au second, est encore là : le premier n'est plus proposé, et
/// « Annuler » ne défait que le second.
#[gpui::test]
fn undo_all_offers_only_the_dismissals_still_in_their_delay(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    wait(Duration::from_secs(5), cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    wait(Duration::from_secs(5), cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    let undone: Vec<String> = fixture
        .asked()
        .into_iter()
        .filter_map(|asked| match asked {
            UiMessage::Undo { undo_token, .. } => Some(undo_token),
            _ => None,
        })
        .collect();
    assert_eq!(undone, ["u-2"], "le jeton échu ne part pas");
    assert_eq!(fixture.shown(cx), [TERRA]);
    assert_eq!(fixture.message(cx), None);
}

/// Le message en pause, fenêtre inactive, ne propose plus un écart dont le
/// jeton est échu : il se retire, et Ctrl+Z n'envoie rien.
#[gpui::test]
fn an_expired_undo_is_withdrawn_even_while_the_message_is_paused(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    cx.deactivate_window();
    cx.run_until_parked();
    wait(Duration::from_secs(5), cx);
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    wait(Duration::from_secs(3), cx);
    assert_eq!(fixture.message(cx), None);
    assert_eq!(fixture.message_button(cx), None);
    cx.update(|window, _| window.activate_window());
    let asked = fixture.asked().len();
    fixture.ctrl_z(cx);
    assert_eq!(fixture.asked().len(), asked, "plus rien à défaire");
    assert_eq!(fixture.shown(cx), [BLENDER]);
}

/// Le délai échu sur « Annuler » qui a le focus : le focus revient à la
/// liste, pas sur un bouton disparu d'où Tab repartirait du haut.
#[gpui::test]
fn an_expired_undo_gives_the_focus_back_to_the_list(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    let (_, undo) = fixture.message_button_focus(cx).unwrap();
    cx.update(|window, cx| window.focus(&undo, cx));
    cx.run_until_parked();
    wait(Duration::from_secs(9), cx);
    assert_eq!(fixture.message_button(cx), None);
    let first = fixture.button(cx, BLENDER, Decision::NotGame);
    assert!(fixture.focused(cx, &first), "le focus est sur la liste");
}

#[gpui::test]
fn it_is_a_game_applies_at_once_without_undo(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.shown(cx), [TERRA]);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_GAME));
    assert_eq!(fixture.message_button(cx), None);
    let previous = fixture.button(cx, TERRA, Decision::Game);
    assert!(fixture.focused(cx, &previous));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 1);
}

/// Un double clic sur « C'est un jeu » ne décide que le programme visé :
/// la ligne suivante, venue sous le pointeur, attend toujours.
#[gpui::test]
fn a_double_click_decides_only_one_program(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    redraw(cx);
    let at = fixture.double_click(cx, "program-game", TERRA);
    let asked = fixture.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let under = cx.debug_bounds(fixture.selector("program-game", BLENDER));
    assert!(
        under.is_some_and(|bounds| bounds.contains(&at)),
        "{BLENDER} est venu sous le pointeur"
    );
    assert_eq!(fixture.shown(cx), [BLENDER]);
}

/// Un jeu reconnu pendant qu'un écart attend : le message de l'écart reste
/// et se défait encore ; celui du jeu le suit.
#[gpui::test]
fn a_game_marked_during_an_undo_waits_for_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_GAME));
}

/// Une décision refusée pendant qu'un écart se défait encore : le message
/// de l'écart reste, avec le focus sur « Annuler », et le temps de l'écart
/// n'est pas perdu. Le refus se dit ensuite.
#[gpui::test]
fn a_refusal_during_an_undo_waits_for_it(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.late("mark_game", Duration::from_secs(1));
    fixture.answer_to("mark_game", Answer::Refuse);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    let (_, undo) = fixture.message_button_focus(cx).unwrap();
    cx.update(|window, cx| window.focus(&undo, cx));
    cx.run_until_parked();
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.shown(cx), [BLENDER], "blender.exe est revenu");
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    assert!(fixture.focused(cx, &undo), "le focus reste sur « Annuler »");

    fixture.answer(Answer::Apply);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
    assert_eq!(fixture.message(cx), Some(refused_text(BLENDER)));
    let back = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(fixture.focused(cx, &back));
}

/// Une annulation refusée, puis un écart plus récent : le message de cet
/// écart s'affiche, son bouton et Ctrl+Z avec, et le refus attend qu'il
/// s'en aille.
#[gpui::test]
fn a_failed_undo_does_not_hide_a_newer_offer(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.late("undo", Duration::from_secs(1));
    fixture.answer_to("undo", Answer::Refuse);
    fixture.ctrl_z(cx);
    fixture.decide(cx, BLENDER, Decision::NotGame);
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));

    fixture.answer_to("undo", Answer::Apply);
    fixture.ctrl_z(cx);
    wait(Duration::from_secs(1), cx);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx), Some(still_dismissed_text(TERRA)));
}

/// Un refus affiché n'est pas remplacé par une confirmation : elle attend
/// qu'il s'en aille.
#[gpui::test]
fn a_confirmation_waits_for_a_refusal(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::Refuse);
    fixture.decide(cx, TERRA, Decision::Game);
    fixture.answer(Answer::Apply);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.shown(cx), [TERRA]);
    assert_eq!(
        fixture.told_during(Duration::from_secs(20), cx),
        [refused_text(TERRA), BLENDER_GAME.to_owned()]
    );
}

fn refused(answer: Answer, cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(answer);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.shown(cx), BOTH, "la base n'a pas changé");
    assert_eq!(fixture.message(cx), Some(refused_text(TERRA)));
    assert_eq!(fixture.message_button(cx), None);
}

#[gpui::test]
fn a_refused_decision_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Refuse, cx);
}

#[gpui::test]
fn a_decision_without_answer_brings_the_row_back_and_says_so(cx: &mut TestAppContext) {
    refused(Answer::Silent, cx);
}

/// Restée sans réponse, la décision peut être écrite plus tard : l'agent le
/// dit en publiant, la ligne part et le message ne dit plus vrai.
#[gpui::test]
fn a_late_write_withdraws_the_refusal(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    fixture.answer(Answer::Silent);
    fixture.decide(cx, TERRA, Decision::Game);
    assert!(fixture.message(cx).is_some());
    let terra = fixture.id(TERRA);
    fixture.store.mark_game(terra, None, 0).unwrap();
    fixture.data_changed(cx);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx), None);
}

/// Restée sans réponse, « Ce n'est pas un jeu » a été écrit plus tard,
/// sans que l'écran l'apprenne ; « C'est un jeu », demandé ensuite, est
/// refusé. La ligne part, et le message dit ce que retient la base.
#[gpui::test]
fn a_refusal_on_a_program_decided_meanwhile_says_what_was_kept(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx);
    fixture.answer(Answer::Silent);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.shown(cx), BOTH);
    let terra = fixture.id(TERRA);
    fixture
        .store
        .dismiss(NotGameTarget::Program { program_id: terra }, 0)
        .unwrap();
    fixture.answer(Answer::Refuse);
    fixture.decide(cx, TERRA, Decision::Game);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx), None, "plus rien à défaire");
}

/// La base illisible après une décision acceptée : rien n'en est conclu,
/// l'écart se défait encore.
#[gpui::test]
fn an_unreadable_base_does_not_turn_a_decision_into_a_refusal(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.answer(Answer::ApplyThenUnreadable);
    fixture.decide(cx, TERRA, Decision::NotGame);
    assert_eq!(fixture.message(cx).as_deref(), Some(TERRA_DISMISSED));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
}

#[gpui::test]
fn an_undo_the_agent_refuses_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.answer(Answer::Refuse);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), [BLENDER]);
    assert_eq!(fixture.message(cx), Some(still_dismissed_text(TERRA)));
}

/// Sans réponse, l'annulation a pu aboutir : seule la base le dit.
#[gpui::test]
fn an_undo_without_answer_that_went_through_says_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.answer(Answer::ApplyUnanswered);
    fixture.ctrl_z(cx);
    assert_eq!(fixture.shown(cx), BOTH);
    assert_eq!(fixture.message(cx), None);
}

#[gpui::test]
fn the_back_link_returns_to_the_games_tab(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    let back = fixture.back(cx);
    cx.update(|window, cx| window.focus(&back, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
}

/// Ouvert au clavier par le lien de la barre d'onglets, l'écran prend le
/// focus sur son lien de retour, d'où Tab mène à la première ligne.
#[gpui::test]
fn opening_from_the_keyboard_puts_the_focus_on_the_back_link(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.open_screen(cx, Screen::Tab(Tab::Games));
    fixture.live(cx, 2);
    let link = fixture
        .shell
        .read_with(cx, |shell, _| shell.unrecognized_link().clone());
    cx.update(|window, cx| window.focus(&link, cx));
    press(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fixture.screen_shown(cx), Screen::Unrecognized);
    let back = fixture.back(cx);
    assert!(fixture.focused(cx, &back), "le focus est au lien de retour");
    press(cx, "tab");
    let first = fixture.button(cx, TERRA, Decision::Game);
    assert!(fixture.focused(cx, &first), "Tab mène à la première ligne");
}

/// « Annuler » pressé depuis l'onglet Jeux : le programme revient, mais le
/// focus ne part pas dans l'écran caché.
#[gpui::test]
fn undo_from_another_screen_leaves_the_focus_there(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.open_screen(cx, Screen::Tab(Tab::Games));
    fixture.press_message_button(cx);
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    assert_eq!(fixture.store.unrecognized_pending().unwrap(), 2);
    let terra = fixture.button(cx, TERRA, Decision::NotGame);
    assert!(!fixture.focused(cx, &terra), "le focus est resté sur Jeux");
}

/// Une annulation refusée et un refus qui arrive après elle attendent
/// derrière le message d'un écart : chacun se dit à son tour, aucun ne
/// remplace l'autre.
#[gpui::test]
fn every_failure_waiting_behind_a_message_is_told(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    played(&fixture.store, "zeta.exe", &[("2026-12-04", 10)]);
    fixture.data_changed(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.late("undo", Duration::from_secs(1));
    fixture.answer_to("undo", Answer::Refuse);
    fixture.answer_to("mark_game", Answer::Refuse);
    fixture.ctrl_z(cx);
    fixture.decide(cx, "zeta.exe", Decision::NotGame);
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(
        fixture.told_during(Duration::from_secs(20), cx),
        [
            "zeta.exe ne sera plus proposé. Temps observé effacé.".to_owned(),
            still_dismissed_text(TERRA),
            refused_text(BLENDER),
        ]
    );
    assert_eq!(fixture.shown(cx), [BLENDER]);
}

/// Un refus attend derrière le message qui défait ; le même programme est
/// redécidé entre-temps, sa ligne partie : le refus ne se dit pas, la
/// nouvelle décision si.
#[gpui::test]
fn a_refusal_is_not_told_while_the_program_is_decided_again(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx);
    fixture.decide(cx, TERRA, Decision::NotGame);
    fixture.answer(Answer::Refuse);
    fixture.decide(cx, BLENDER, Decision::Game);
    fixture.answer(Answer::Apply);
    fixture.late("mark_game", Duration::from_secs(10));
    fixture.decide(cx, BLENDER, Decision::Game);
    assert_eq!(fixture.shown(cx), Vec::<String>::new());
    wait(motion::UNDO_DELAY, cx);
    assert_eq!(fixture.message(cx), None);
    wait(Duration::from_secs(2), cx);
    assert_eq!(fixture.message(cx).as_deref(), Some(BLENDER_GAME));
}

/// Le coût d'une image selon la longueur de la liste
/// (docs/perf/non-reconnus.md). Ignoré par défaut :
/// `cargo test --release -p tdj-ui --lib bench_unrecognized -- --ignored --nocapture`.
/// `TDJ_BENCH_PROGRAMS` (200) et `TDJ_BENCH_FRAMES` (30) règlent la taille.
#[gpui::test]
#[ignore = "banc"]
fn bench_unrecognized(cx: &mut TestAppContext) {
    let programs = setting("TDJ_BENCH_PROGRAMS", 200);
    let frames = setting("TDJ_BENCH_FRAMES", 30);
    let (fixture, cx) = Fixture::open(cx, Screen::Unrecognized, |store| {
        without_fsync(store);
        for i in 0..programs {
            let name = format!("outil-{i:04}.exe");
            played(store, &name, &[("2026-12-01", 30), ("2026-12-03", 20)]);
        }
    });
    assert_eq!(fixture.shown(cx).len(), programs);
    println!(
        "{programs} programmes non reconnus, une image : {}",
        frame_timings(frames, cx)
    );
}
