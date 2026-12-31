//! Le menu Corriger de la fiche, dans la vraie fenêtre : chaque entrée
//! passe par l'agent de `screens::testing`, qui écrit dans la base comme
//! le vrai, et la fiche dit ce qui a eu lieu.

use std::time::Duration;

use gpui::{FocusHandle, Modifiers, TestAppContext, VisualTestContext};
use tdj_core::friends::{Friend, Reading, Tie};
use tdj_core::identity::Title;
use tdj_core::model::{GameId, Launcher, SessionId, SourceKind};
use tdj_core::protocol::{NotGameTarget, UiMessage};
use tdj_store::Store;

use crate::screens::game::GameSheet;
use crate::screens::game::menus::Popup;
use crate::screens::testing::{
    Answer, Fixture, double_click, marked_game as game, played, press, redraw, wait,
};
use crate::tab::{Screen, Tab};

const ASTERIE: &str = "Astérie";
const ORBITE: &str = "Orbite basse";
const COEUR: &str = "Cœur de pierre";

struct Games {
    asterie: GameId,
    orbite: GameId,
    coeur: GameId,
}

/// Trois jeux ; Astérie a trois sessions, la plus récente samedi. La
/// fiche d'Astérie est ouverte depuis l'onglet Jeux.
fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext, Games) {
    open_with(cx, |_, _| {})
}

/// Comme [`open`] ; `more` écrit encore dans la base avant l'ouverture.
fn open_with(
    cx: &mut TestAppContext,
    more: impl FnOnce(&mut Store, &Games),
) -> (Fixture, &mut VisualTestContext, Games) {
    let mut ids = None;
    let (fixture, cx) = Fixture::open(cx, Screen::Tab(Tab::Games), |store| {
        let games = Games {
            asterie: game(
                store,
                ASTERIE,
                &[("2026-12-01", 60), ("2026-12-03", 30), ("2026-12-05", 45)],
            ),
            orbite: game(store, ORBITE, &[("2026-12-04", 120)]),
            coeur: game(store, COEUR, &[("2026-11-20", 20)]),
        };
        more(store, &games);
        ids = Some(games);
    });
    let games = ids.unwrap();
    fixture.open_screen(cx, Screen::Game(games.asterie, Tab::Games));
    redraw(cx);
    (fixture, cx, games)
}

fn read<R>(fixture: &Fixture, cx: &mut VisualTestContext, f: impl FnOnce(&GameSheet) -> R) -> R {
    let sheet = fixture.game(cx);
    sheet.read_with(cx, |sheet, _| f(sheet))
}

/// Le nom que la fiche montre.
fn title(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    read(fixture, cx, |sheet| sheet.shown_name().expect("fiche lue"))
}

/// Les sessions dont la ligne est dessinée, la plus récente en premier.
fn rows(fixture: &Fixture, cx: &mut VisualTestContext) -> Vec<SessionId> {
    let ids: Vec<SessionId> = read(fixture, cx, |sheet| {
        sheet
            .detail()
            .map(|d| d.sessions.iter().map(|s| s.id).collect())
            .unwrap_or_default()
    });
    redraw(cx);
    ids.into_iter()
        .filter(|id| {
            cx.debug_bounds(selector("game-session-more", *id))
                .is_some()
        })
        .collect()
}

fn selector(button: &str, id: SessionId) -> &'static str {
    Box::leak(format!("{button}-{}", id.0).into_boxed_str())
}

fn split_entry(game: GameId) -> &'static str {
    Box::leak(format!("menu-split-{}", game.0).into_boxed_str())
}

fn more(fixture: &Fixture, cx: &mut VisualTestContext) -> FocusHandle {
    read(fixture, cx, |sheet| sheet.more_focus.clone())
}

fn pencil(fixture: &Fixture, cx: &mut VisualTestContext) -> FocusHandle {
    read(fixture, cx, |sheet| sheet.rename_focus.clone())
}

fn session_more(fixture: &Fixture, cx: &mut VisualTestContext, id: SessionId) -> FocusHandle {
    read(fixture, cx, |sheet| {
        sheet
            .sessions
            .buttons(id)
            .expect("« … » de la session")
            .clone()
    })
}

/// Le rang de l'entrée du menu qui a le focus.
fn focused_entry(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<usize> {
    let sheet = fixture.game(cx);
    cx.update(|window, cx| sheet.read(cx).menu_focus.focused(window))
}

fn menu_open(cx: &mut VisualTestContext) -> bool {
    redraw(cx);
    cx.debug_bounds("game-menu").is_some()
}

/// Parmi `candidates`, les éléments dessinés, de haut en bas.
fn drawn(cx: &mut VisualTestContext, candidates: &[&'static str]) -> Vec<&'static str> {
    redraw(cx);
    let mut found: Vec<(gpui::Pixels, &'static str)> = candidates
        .iter()
        .filter_map(|s| cx.debug_bounds(s).map(|bounds| (bounds.origin.y, *s)))
        .collect();
    found.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    found.into_iter().map(|(_, s)| s).collect()
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} n'est pas dessiné"))
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn focus(cx: &mut VisualTestContext, handle: &FocusHandle) {
    cx.update(|window, cx| window.focus(handle, cx));
    cx.run_until_parked();
}

/// Une touche, puis l'écran redessiné.
fn key(cx: &mut VisualTestContext, key: &'static str) {
    press(cx, key);
    cx.run_until_parked();
    redraw(cx);
}

fn renaming(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<String> {
    let state = read(fixture, cx, |sheet| {
        sheet.floating.rename().map(|r| r.state().clone())
    })?;
    Some(state.read_with(cx, |state, _| state.value().to_string()))
}

fn merge_names(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<Vec<String>> {
    let picker = read(fixture, cx, |sheet| match sheet.floating.popup() {
        Some(Popup::Merge(picker)) => Some(picker.clone()),
        _ => None,
    })?;
    Some(picker.read_with(cx, |picker, _| picker.names_for_test()))
}

const GAME_ENTRIES: [&str; 6] = [
    "menu-rename",
    "menu-merge",
    "menu-split-many",
    "menu-not-game",
    "menu-delete",
    "menu-delete-session",
];

#[gpui::test]
fn the_correct_menu_lists_rename_merge_not_a_game_then_delete(cx: &mut TestAppContext) {
    let (_fixture, cx, _) = open(cx);
    assert!(!menu_open(cx));
    click(cx, "game-more");
    assert_eq!(
        drawn(cx, &GAME_ENTRIES),
        ["menu-rename", "menu-merge", "menu-not-game", "menu-delete"]
    );
}

/// Le menu tombe 4 px sous le bouton qui l'ouvre, bord droit sur son bord
/// droit : celui de l'en-tête comme celui d'une session.
#[gpui::test]
fn the_menu_hangs_under_its_button(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    for trigger in ["game-more", selector("game-session-more", all[1])] {
        click(cx, trigger);
        redraw(cx);
        let button = cx.debug_bounds(trigger).unwrap();
        let menu = cx.debug_bounds("game-menu").unwrap();
        assert_eq!(menu.top(), button.bottom() + gpui::px(4.), "{trigger}");
        assert_eq!(menu.right(), button.right(), "{trigger}");
        key(cx, "escape");
    }
}

/// Au clavier : Entrée sur « … » ouvre le menu, le focus sur sa première
/// entrée ; les flèches, Début et Fin passent d'une entrée à l'autre sans
/// sortir ; Échap, Tab et Maj+Tab le ferment et rendent le focus au « … ».
#[gpui::test]
fn the_menu_opens_from_the_keyboard_and_escape_returns_to_its_button(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let more = more(&fixture, cx);
    focus(cx, &more);
    key(cx, "enter");
    assert!(menu_open(cx));
    assert_eq!(focused_entry(&fixture, cx), Some(0));
    key(cx, "down");
    assert_eq!(focused_entry(&fixture, cx), Some(1));
    key(cx, "end");
    assert_eq!(focused_entry(&fixture, cx), Some(3));
    key(cx, "down");
    assert_eq!(focused_entry(&fixture, cx), Some(0), "les flèches tournent");
    key(cx, "up");
    assert_eq!(focused_entry(&fixture, cx), Some(3));
    key(cx, "escape");
    assert!(!menu_open(cx));
    assert!(fixture.focused(cx, &more));
    for tab in ["tab", "shift-tab"] {
        key(cx, "enter");
        assert!(menu_open(cx));
        key(cx, tab);
        assert!(!menu_open(cx), "{tab} ferme le menu");
        assert!(fixture.focused(cx, &more), "{tab} rend le focus au « … »");
    }
    // « Fusionner avec… » aussi.
    key(cx, "enter");
    key(cx, "down");
    key(cx, "enter");
    assert!(cx.debug_bounds("merge-dialog").is_some());
    assert!(cx.debug_bounds("merge-caption").is_some());
    key(cx, "tab");
    assert!(cx.debug_bounds("merge-dialog").is_none());
    assert!(fixture.focused(cx, &more));
    assert!(fixture.asked().is_empty());
}

#[gpui::test]
fn a_click_outside_closes_the_menu(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    click(cx, "game-more");
    assert!(menu_open(cx));
    click(cx, "game-name");
    assert!(!menu_open(cx));
    assert!(fixture.asked().is_empty());
}

/// Le « … » referme le menu qu'il a ouvert ; celui d'une autre session
/// ouvre le sien dès le premier clic.
#[gpui::test]
fn the_button_that_opened_a_menu_closes_it(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    click(cx, "game-more");
    assert!(menu_open(cx));
    click(cx, "game-more");
    assert!(!menu_open(cx));
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    assert!(cx.debug_bounds("menu-delete-session").is_some());
    // La ligne d'en dessous est sous le menu ; celle d'après est libre.
    click(cx, selector("game-session-more", all[2]));
    assert!(menu_open(cx), "le menu de l'autre session s'ouvre");
    let third = session_more(&fixture, cx, all[2]);
    assert_eq!(focused_entry(&fixture, cx), Some(0));
    click(cx, selector("game-session-more", all[2]));
    assert!(!menu_open(cx));
    assert!(fixture.focused(cx, &third));
    assert!(fixture.asked().is_empty());
}

/// « Renommer » : le nom devient un champ, tout sélectionné ; ce qui est
/// tapé le remplace, Entrée l'envoie et la fiche le montre, sans message ;
/// le focus revient au crayon.
#[gpui::test]
fn renaming_sends_the_typed_name_and_shows_it(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    click(cx, "game-more");
    key(cx, "enter");
    assert_eq!(renaming(&fixture, cx).as_deref(), Some(ASTERIE));
    assert!(!menu_open(cx));
    cx.simulate_input("  Astérie : édition complète ");
    key(cx, "enter");
    assert_eq!(renaming(&fixture, cx), None);
    assert_eq!(title(&fixture, cx), "Astérie : édition complète");
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::RenameGame { game_id, name, .. }]
            if *game_id == games.asterie && name == "Astérie : édition complète"
    ));
    assert_eq!(fixture.message(cx), None);
    let pencil = pencil(&fixture, cx);
    assert!(fixture.focused(cx, &pencil));
}

/// Un nom vidé, ou laissé tel quel, garde l'ancien : rien n'est demandé,
/// rien n'est dit. Échap rend le nom d'avant la frappe.
#[gpui::test]
fn an_empty_or_unchanged_name_keeps_the_old_one(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    key(cx, "backspace");
    assert_eq!(renaming(&fixture, cx).as_deref(), Some(""));
    key(cx, "enter");
    assert_eq!(renaming(&fixture, cx), None);
    assert_eq!(title(&fixture, cx), ASTERIE);
    // Inchangé.
    fixture.press_button(cx, &pencil);
    key(cx, "enter");
    // Échap, après une frappe.
    fixture.press_button(cx, &pencil);
    cx.simulate_input("Autre chose");
    key(cx, "escape");
    assert_eq!(renaming(&fixture, cx), None);
    assert_eq!(title(&fixture, cx), ASTERIE);
    assert!(fixture.focused(cx, &pencil));
    assert!(fixture.asked().is_empty(), "{:?}", fixture.asked());
    assert_eq!(fixture.message(cx), None);
}

#[gpui::test]
fn a_refused_rename_says_so_and_keeps_the_name(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    fixture.answer(Answer::Refuse);
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    cx.simulate_input("Astéroïde");
    key(cx, "enter");
    assert_eq!(title(&fixture, cx), ASTERIE);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie garde son nom\u{a0}: le changement n’a pas pu être enregistré.")
    );
}

/// « Fusionner avec… » : le champ prend le focus, les autres jeux suivent
/// du plus joué au moins joué ; les flèches choisissent, Entrée fusionne.
/// La fiche devient celle du jeu gardé, qui compte le jeu absorbé.
#[gpui::test]
fn merging_picks_a_game_with_the_arrows_and_opens_its_sheet(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    click(cx, "game-more");
    click(cx, "menu-merge");
    assert!(cx.debug_bounds("merge-dialog").is_some());
    assert_eq!(
        merge_names(&fixture, cx).unwrap(),
        [ORBITE, COEUR],
        "Astérie n'y est pas"
    );
    key(cx, "down");
    key(cx, "enter");
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::MergeGames { source_id, target_id, .. }]
            if *source_id == games.asterie && *target_id == games.coeur
    ));
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.coeur, Tab::Games)
    );
    assert_eq!(title(&fixture, cx), COEUR);
    let absorbed = read(&fixture, cx, |sheet| {
        sheet.detail().unwrap().absorbed.clone()
    });
    assert_eq!(absorbed.len(), 1);
    assert_eq!(absorbed[0].name, ASTERIE);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie fusionné avec Cœur de pierre.")
    );
    // Astérie n'avait rien absorbé : « Annuler » le sépare de nouveau.
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::SplitGame { game_id, .. }) if *game_id == games.asterie
    ));
    assert_eq!(fixture.message(cx), None, "l'annulation a abouti");
    let absorbed = read(&fixture, cx, |sheet| sheet.detail().unwrap().absorbed.len());
    assert_eq!(absorbed, 0);
    let list = fixture.games(cx);
    assert!(
        list.read_with(cx, |list, _| list.names_for_test())
            .contains(&ASTERIE.to_owned())
    );
}

/// Un jeu qui en avait déjà absorbé d'autres : « Séparer » le rendrait
/// seul, sans eux. Pas d'« Annuler », le message dit ce qui défait la
/// fusion.
#[gpui::test]
fn merging_a_game_that_absorbed_others_says_how_to_undo_it(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open_with(cx, |store, games| {
        store.merge_games(games.orbite, games.asterie).unwrap();
    });
    click(cx, "game-more");
    click(cx, "menu-merge");
    key(cx, "enter");
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.coeur, Tab::Games)
    );
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some(
            "Astérie fusionné avec Cœur de pierre. «\u{a0}Séparer\u{a0}», dans Corriger, le \
             défait."
        )
    );
    assert_eq!(fixture.message_button(cx), None);
}

/// Taper filtre ; un clic sur une ligne fusionne, une seule fois au
/// double clic.
#[gpui::test]
fn merging_filters_as_you_type_and_a_double_click_merges_once(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    click(cx, "game-more");
    click(cx, "menu-merge");
    cx.simulate_input("orb");
    redraw(cx);
    assert_eq!(merge_names(&fixture, cx).unwrap(), [ORBITE]);
    let row: &'static str = Box::leak(format!("merge-row-{}", games.orbite.0).into_boxed_str());
    double_click(cx, row);
    assert_eq!(fixture.asked().len(), 1, "{:?}", fixture.asked());
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.orbite, Tab::Games)
    );
}

/// Sur une grande bibliothèque, seules les lignes visibles sont dessinées ;
/// la liste suit la ligne choisie au clavier, et Entrée prend bien celle-là.
#[gpui::test]
fn the_merge_picker_draws_only_the_rows_in_view(cx: &mut TestAppContext) {
    let mut others = Vec::new();
    let (fixture, cx, _) = open_with(cx, |store, _| {
        for index in 0..60 {
            others.push(game(
                store,
                &format!("Jeu {index:02}"),
                &[("2026-11-01", 5)],
            ));
        }
    });
    click(cx, "game-more");
    click(cx, "menu-merge");
    let rows: Vec<&'static str> = others
        .iter()
        .map(|id| &*Box::leak(format!("merge-row-{}", id.0).into_boxed_str()))
        .collect();
    let shown = drawn(cx, &rows);
    assert!((1..12).contains(&shown.len()), "{shown:?}");
    let last = rows[rows.len() - 1];
    assert!(!shown.contains(&last));
    // Orbite et Cœur de pierre, plus joués, viennent avant.
    for _ in 0..others.len() + 1 {
        key(cx, "down");
    }
    assert!(drawn(cx, &rows).contains(&last));
    key(cx, "enter");
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::MergeGames { target_id, .. }] if target_id == others.last().unwrap()
    ));
}

/// Nom court ou très long, chaque ligne prend toute la largeur de la liste :
/// le survol la couvre, et les temps de jeu s'alignent à droite.
#[gpui::test]
fn merge_rows_span_the_list_whatever_the_name(cx: &mut TestAppContext) {
    let mut long = None;
    let (_fixture, cx, games) = open_with(cx, |store, _| {
        let name = "Les Chroniques interminables du royaume oublié ".repeat(4);
        long = Some(game(store, name.trim(), &[("2026-11-01", 20)]));
    });
    click(cx, "game-more");
    click(cx, "menu-merge");
    redraw(cx);
    let list = cx.debug_bounds("merge-games").unwrap();
    for id in [games.orbite, games.coeur, long.unwrap()] {
        let leak = |part: &str| &*Box::leak(format!("merge-{part}-{}", id.0).into_boxed_str());
        let row = cx.debug_bounds(leak("row")).unwrap();
        assert_eq!((row.left(), row.right()), (list.left(), list.right()));
        let time = cx.debug_bounds(leak("time")).unwrap();
        assert_eq!(time.right(), row.right() - crate::theme::space::S2);
    }
}

/// Échap vide le champ s'il contient du texte, puis ferme ; le focus
/// revient au « … ».
#[gpui::test]
fn escape_in_the_merge_picker_clears_then_closes(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    click(cx, "game-more");
    click(cx, "menu-merge");
    cx.simulate_input("zzz");
    redraw(cx);
    assert_eq!(merge_names(&fixture, cx).unwrap(), Vec::<String>::new());
    key(cx, "escape");
    assert_eq!(merge_names(&fixture, cx).unwrap(), [ORBITE, COEUR]);
    key(cx, "escape");
    assert_eq!(merge_names(&fixture, cx), None);
    let more = more(&fixture, cx);
    assert!(fixture.focused(cx, &more));
    assert!(fixture.asked().is_empty());
}

/// « Séparer <jeu> » rend au jeu absorbé son nom et ses sessions.
#[gpui::test]
fn splitting_gives_an_absorbed_game_back(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open_with(cx, |store, games| {
        store.merge_games(games.coeur, games.asterie).unwrap();
    });
    let split = split_entry(games.coeur);
    click(cx, "game-more");
    assert_eq!(
        drawn(cx, &[GAME_ENTRIES.as_slice(), &[split]].concat()),
        [
            "menu-rename",
            "menu-merge",
            split,
            "menu-not-game",
            "menu-delete"
        ]
    );
    click(cx, split);
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::SplitGame { game_id, .. }] if *game_id == games.coeur
    ));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Cœur de pierre et Astérie sont de nouveau séparés.")
    );
    let absorbed = read(&fixture, cx, |sheet| sheet.detail().unwrap().absorbed.len());
    assert_eq!(absorbed, 0);
    let more = more(&fixture, cx);
    assert!(fixture.focused(cx, &more));
    click(cx, "game-more");
    assert!(cx.debug_bounds(split).is_none());
    key(cx, "escape");
    // « Annuler » le fusionne de nouveau.
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::MergeGames { source_id, target_id, .. })
            if *source_id == games.coeur && *target_id == games.asterie
    ));
    assert_eq!(fixture.message(cx), None, "l'annulation a abouti");
    let absorbed = read(&fixture, cx, |sheet| sheet.detail().unwrap().absorbed.len());
    assert_eq!(absorbed, 1);
}

/// Astérie fusionnée avec Cœur de pierre, puis Cœur de pierre supprimé :
/// « Tout annuler » défait d'abord la suppression, la plus récente, puis la
/// fusion, qui sans cela serait refusée sur un jeu en cours d'effacement.
#[gpui::test(iterations = 12)]
fn undo_all_undoes_the_newest_first(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    let list = fixture.games(cx);
    let before = list.read_with(cx, |list, _| list.names_for_test());
    click(cx, "game-more");
    click(cx, "menu-merge");
    key(cx, "down");
    key(cx, "enter");
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.coeur, Tab::Games)
    );
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    assert_eq!(fixture.message(cx), None, "tout a été défait");
    assert_eq!(list.read_with(cx, |list, _| list.names_for_test()), before);
}

/// Cœur de pierre séparé d'Astérie, puis fusionné de nouveau : « Tout
/// annuler » revient à l'état de départ, et ne dit d'aucune des deux
/// qu'elle est restée en place.
#[gpui::test(iterations = 4)]
fn undoing_a_split_and_the_merge_back_reports_both_undone(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open_with(cx, |store, games| {
        store.merge_games(games.coeur, games.asterie).unwrap();
    });
    click(cx, "game-more");
    click(cx, split_entry(games.coeur));
    fixture.open_screen(cx, Screen::Game(games.coeur, Tab::Games));
    click(cx, "game-more");
    click(cx, "menu-merge");
    cx.simulate_input("ast");
    redraw(cx);
    key(cx, "enter");
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::MergeGames { source_id, target_id, .. })
            if *source_id == games.coeur && *target_id == games.asterie
    ));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    assert_eq!(fixture.message(cx), None, "rien n'est resté en place");
    let absorbed = read(&fixture, cx, |sheet| {
        sheet.detail().unwrap().absorbed.clone()
    });
    assert_eq!(
        absorbed.iter().map(|a| a.id).collect::<Vec<_>>(),
        [games.coeur]
    );
}

/// Le libellé d'une entrée en occupe toute la hauteur : l'infobulle d'un
/// nom coupé, posée à côté du menu à la hauteur du libellé, s'aligne sur le
/// haut de l'entrée.
#[gpui::test]
fn an_entry_label_spans_its_entry(cx: &mut TestAppContext) {
    let (_fixture, cx, games) = open_with(cx, |store, games| {
        store.merge_games(games.coeur, games.asterie).unwrap();
    });
    click(cx, "game-more");
    let entry = cx.debug_bounds(split_entry(games.coeur)).unwrap();
    let label = Box::leak(format!("{}-label", split_entry(games.coeur)).into_boxed_str());
    let label = cx.debug_bounds(label).unwrap();
    assert_eq!(label.top(), entry.top());
    assert_eq!(label.bottom(), entry.bottom());
}

/// L'infobulle d'un nom coupé dans le menu se pose à sa gauche, son bord
/// droit à 8 px de la bordure du menu, à la hauteur de l'entrée.
#[gpui::test]
fn a_menu_tooltip_sits_8_px_left_of_the_menu_border(cx: &mut TestAppContext) {
    let mut long = None;
    let (_fixture, cx, _) = open_with(cx, |store, games| {
        let id = game(
            store,
            "Chroniques d'Alderia : L'Héritage des Sept Couronnes, Édition Définitive",
            &[("2026-11-02", 10)],
        );
        store.merge_games(id, games.asterie).unwrap();
        long = Some(id);
    });
    click(cx, "game-more");
    let entry = cx.debug_bounds(split_entry(long.unwrap())).unwrap();
    cx.simulate_mouse_move(entry.center(), None, Modifiers::none());
    wait(crate::theme::motion::TOOLTIP_DELAY * 2, cx);
    redraw(cx);
    let menu = cx.debug_bounds("game-menu").unwrap();
    let tooltip = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert_eq!(tooltip.right() + gpui::px(8.), menu.left());
    assert_eq!(tooltip.top(), entry.top());
}

/// « Ce n'est pas un jeu » et « Supprimer le jeu » donnent leur explication
/// au survol de leur libellé, qui occupe presque toute l'entrée, et pas
/// seulement de leur icône.
#[gpui::test]
fn an_explained_entry_shows_its_tip_over_its_label(cx: &mut TestAppContext) {
    let (_fixture, cx, _) = open(cx);
    for (entry, tip) in [
        ("menu-not-game", "infobulle de « Ce n'est pas un jeu »"),
        ("menu-delete", "infobulle de « Supprimer le jeu »"),
    ] {
        click(cx, "game-more");
        let row = cx.debug_bounds(entry).unwrap();
        let label = Box::leak(format!("{entry}-label").into_boxed_str());
        let label = cx.debug_bounds(label).unwrap();
        cx.simulate_mouse_move(label.center(), None, Modifiers::none());
        wait(crate::theme::motion::TOOLTIP_DELAY * 2, cx);
        redraw(cx);
        let menu = cx.debug_bounds("game-menu").unwrap();
        let shown = cx.debug_bounds("tooltip").expect(tip);
        assert_eq!(shown.right() + gpui::px(8.), menu.left(), "{tip}");
        assert_eq!(shown.top(), row.top(), "{tip}");
        key(cx, "escape");
    }
}

/// Le titre d'un menu et celui de « Fusionner avec… » commencent dans la
/// colonne des icônes et des jaquettes en dessous.
#[gpui::test]
fn panel_titles_line_up_with_the_icons_below(cx: &mut TestAppContext) {
    let mut absorbed = Vec::new();
    let (fixture, cx, games) = open_with(cx, |store, games| {
        for name in ["Un", "Deux", "Trois", "Quatre"] {
            let id = game(store, name, &[("2026-11-01", 5)]);
            store.merge_games(id, games.asterie).unwrap();
            absorbed.push(id);
        }
    });
    click(cx, "game-more");
    click(cx, "menu-split-many");
    let title = cx.debug_bounds("menu-title").unwrap();
    let icon = Box::leak(format!("{}-icon", split_entry(absorbed[0])).into_boxed_str());
    assert_eq!(title.left(), cx.debug_bounds(icon).unwrap().left());
    key(cx, "escape");
    fixture.open_screen(cx, Screen::Game(games.orbite, Tab::Games));
    click(cx, "game-more");
    click(cx, "menu-merge");
    let title = cx.debug_bounds("merge-title").unwrap();
    let cover = Box::leak(format!("merge-cover-{}", games.asterie.0).into_boxed_str());
    assert_eq!(title.left(), cx.debug_bounds(cover).unwrap().left());
}

/// Plus de trois jeux absorbés : « Séparer… » ouvre leur liste, dans le
/// même menu ; Échap ferme tout et rend le focus au « … ».
#[gpui::test]
fn more_than_three_absorbed_games_are_split_from_a_list(cx: &mut TestAppContext) {
    let mut absorbed = Vec::new();
    let (fixture, cx, _) = open_with(cx, |store, games| {
        for name in ["Un", "Deux", "Trois", "Quatre"] {
            let id = game(store, name, &[("2026-11-01", 5)]);
            store.merge_games(id, games.asterie).unwrap();
            absorbed.push(id);
        }
    });
    let entries: Vec<&'static str> = absorbed.iter().map(|id| split_entry(*id)).collect();
    click(cx, "game-more");
    assert!(drawn(cx, &entries).is_empty());
    assert!(cx.debug_bounds("menu-split-many").is_some());
    let more = more(&fixture, cx);
    click(cx, "menu-split-many");
    assert_eq!(drawn(cx, &entries).len(), 4);
    assert_eq!(focused_entry(&fixture, cx), Some(0));
    key(cx, "escape");
    assert!(!menu_open(cx));
    assert!(fixture.focused(cx, &more));
}

/// « Supprimer la session », au clavier : la ligne part, le focus passe au
/// « … » de la suivante, ou de la précédente pour la dernière ; le message
/// propose d'annuler, puis de tout annuler, et Ctrl+Z rend les deux.
#[gpui::test]
fn deleted_sessions_leave_with_focus_on_a_neighbour_and_come_back(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    assert_eq!(all.len(), 3);
    let middle = session_more(&fixture, cx, all[1]);
    focus(cx, &middle);
    key(cx, "enter");
    assert!(menu_open(cx));
    assert_eq!(focused_entry(&fixture, cx), Some(0));
    key(cx, "enter");
    assert_eq!(rows(&fixture, cx), [all[0], all[2]]);
    let last = session_more(&fixture, cx, all[2]);
    assert!(fixture.focused(cx, &last), "le focus passe à la suivante");
    assert_eq!(fixture.message(cx).as_deref(), Some("Session supprimée."));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    // La dernière : le focus remonte à la précédente.
    key(cx, "enter");
    key(cx, "enter");
    assert_eq!(rows(&fixture, cx), [all[0]]);
    let first = session_more(&fixture, cx, all[0]);
    assert!(
        fixture.focused(cx, &first),
        "le focus passe à la précédente"
    );
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("2\u{a0}sessions supprimées.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    fixture.ctrl_z(cx);
    assert_eq!(rows(&fixture, cx), all);
    assert_eq!(fixture.message(cx), None);
    assert!(fixture.focused(cx, &first));
}

/// Une session en cours ne se supprime pas : pas de « … » sur sa ligne.
#[gpui::test]
fn an_open_session_has_no_actions(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open_with(cx, |store, games| {
        store
            .connection()
            .execute(
                "UPDATE session SET is_open = 1 WHERE id = (SELECT MAX(id) FROM session
                 WHERE origin_game_id = ?1)",
                [games.asterie.0],
            )
            .unwrap();
    });
    let _ = games;
    let sessions: Vec<(SessionId, bool)> = read(&fixture, cx, |sheet| {
        let detail = sheet.detail().unwrap();
        detail.sessions.iter().map(|s| (s.id, s.is_open)).collect()
    });
    redraw(cx);
    for (id, is_open) in sessions {
        let drawn = cx.debug_bounds(selector("game-session-more", id)).is_some();
        assert_eq!(drawn, !is_open, "session {id:?}");
    }
}

/// « Supprimer le jeu » : retour à l'onglet Jeux, le focus sur la ligne qui
/// prend sa place ; le message propose d'annuler, et Ctrl+Z le rend.
#[gpui::test]
fn deleting_the_game_returns_to_games_and_can_be_undone(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    let list = fixture.games(cx);
    let before = list.read_with(cx, |list, _| list.names_for_test());
    let at = before.iter().position(|name| name == ASTERIE).unwrap();
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::DeleteGame { game_id, .. }] if *game_id == games.asterie
    ));
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    let after = list.read_with(cx, |list, _| list.names_for_test());
    assert!(!after.contains(&ASTERIE.to_owned()));
    let in_place = &after[at.min(after.len() - 1)];
    let row = list
        .read_with(cx, |list, _| list.row_focus_for_test(in_place))
        .unwrap();
    assert!(fixture.focused(cx, &row), "{in_place} prend sa place");
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie supprimé avec son historique. Il sera de nouveau suivi s’il est relancé.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    let back = list.read_with(cx, |list, _| list.names_for_test());
    assert_eq!(back, before);
    assert_eq!(fixture.message(cx), None);
}

/// « Ce n'est pas un jeu » écarte ses programmes : retour à Jeux, et le
/// message le dit, « Annuler » à l'appui. Le jeu reste, sans session : la
/// fiche ne prend pas la demande pour un refus.
#[gpui::test]
fn not_a_game_dismisses_it_and_returns_to_games(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    click(cx, "game-more");
    click(cx, "menu-not-game");
    assert!(matches!(
        fixture.asked().as_slice(),
        [UiMessage::MarkNotGame { target: NotGameTarget::Game { game_id }, .. }]
            if *game_id == games.asterie
    ));
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie n’est plus suivi. Sessions effacées.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    assert_eq!(fixture.message(cx), None, "l'annulation a abouti");
    fixture.open_screen(cx, Screen::Game(games.asterie, Tab::Games));
    assert_eq!(rows(&fixture, cx).len(), 3);
}

/// Un jeu sans programme à écarter n'offre pas « Ce n'est pas un jeu ».
#[gpui::test]
fn a_game_without_programs_has_no_not_a_game_entry(cx: &mut TestAppContext) {
    let mut lonely = None;
    let (fixture, cx, _) = open_with(cx, |store, _| {
        let title = Title {
            name: "Solitaire".into(),
            source: SourceKind::Launcher(Launcher::Steam),
            external_id: "solitaire".into(),
        };
        lonely = Some(store.game_for_title(&title, 0).unwrap());
    });
    fixture.open_screen(cx, Screen::Game(lonely.unwrap(), Tab::Games));
    click(cx, "game-more");
    assert_eq!(
        drawn(cx, &GAME_ENTRIES),
        ["menu-rename", "menu-merge", "menu-delete"]
    );
}

/// « Ce n'est pas un jeu » sur un jeu importé d'un launcher, sans
/// programme à lui, où Cœur de pierre a été fusionné : il part de Jeux avec
/// lui, et le message garde « Annuler », qui les rend tous deux.
#[gpui::test]
fn not_a_game_on_a_merge_target_without_programs_can_be_undone(cx: &mut TestAppContext) {
    let mut potager = None;
    let (fixture, cx, _) = open_with(cx, |store, games| {
        let title = Title {
            name: "Potager".into(),
            source: SourceKind::Launcher(Launcher::Gog),
            external_id: "potager".into(),
        };
        let id = store.game_for_title(&title, 0).unwrap();
        store
            .connection()
            .execute(
                "INSERT INTO prior_time VALUES (?1, 'gog', 3600000, 0)",
                [id.0],
            )
            .unwrap();
        store.merge_games(games.coeur, id).unwrap();
        potager = Some(id);
    });
    let list = fixture.games(cx);
    let before = list.read_with(cx, |list, _| list.names_for_test());
    fixture.open_screen(cx, Screen::Game(potager.unwrap(), Tab::Games));
    click(cx, "game-more");
    click(cx, "menu-not-game");
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    let after = list.read_with(cx, |list, _| list.names_for_test());
    assert!(!after.contains(&"Potager".to_owned()), "{after:?}");
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Potager n’est plus suivi. Sessions effacées.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    assert_eq!(fixture.message(cx), None, "l'annulation a abouti");
    assert_eq!(list.read_with(cx, |list, _| list.names_for_test()), before);
}

#[gpui::test]
fn a_refused_session_deletion_brings_its_row_back(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    fixture.answer(Answer::Refuse);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    click(cx, "menu-delete-session");
    assert_eq!(rows(&fixture, cx), all);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("La session n’a pas été supprimée\u{a0}: la demande n’a pas pu être enregistrée.")
    );
    assert_eq!(fixture.message_button(cx), None);
}

/// Une suppression refusée pendant que la précédente peut encore se
/// défaire : le focus reste sur « Annuler », toujours affiché.
#[gpui::test]
fn a_refusal_while_an_undo_is_offered_keeps_the_focus_on_it(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    click(cx, "menu-delete-session");
    fixture.late("delete_session", Duration::from_secs(1));
    fixture.answer_to("delete_session", Answer::Refuse);
    click(cx, selector("game-session-more", all[1]));
    click(cx, "menu-delete-session");
    let (_, undo) = fixture.message_button_focus(cx).unwrap();
    focus(cx, &undo);
    assert_eq!(rows(&fixture, cx), [all[2]], "la réponse n'est pas là");
    wait(Duration::from_secs(1), cx);
    assert_eq!(
        rows(&fixture, cx),
        [all[1], all[2]],
        "la demande est refusée"
    );
    assert_eq!(fixture.message(cx).as_deref(), Some("Session supprimée."));
    assert!(fixture.focused(cx, &undo), "le focus reste sur « Annuler »");
}

/// Un jeu supprimé depuis sa fiche se défait encore depuis les programmes
/// non reconnus : « Annuler » y garde le focus, jusqu'à ce que le message
/// s'en aille.
#[gpui::test]
fn the_undo_of_a_game_keeps_the_focus_on_the_unrecognized_screen(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open_with(cx, |store, _| {
        played(store, "TerraNova.x86_64", &[("2026-12-04", 50)]);
    });
    click(cx, "game-more");
    click(cx, "menu-delete");
    fixture.open_screen(cx, Screen::Unrecognized);
    let (_, undo) = fixture.message_button_focus(cx).unwrap();
    focus(cx, &undo);
    redraw(cx);
    assert!(fixture.focused(cx, &undo), "le focus reste sur « Annuler »");
    press(cx, "enter");
    redraw(cx);
    assert!(!fixture.focused(cx, &undo), "le message est parti");
    assert_eq!(fixture.message_button(cx), None);
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::Undo { .. })
    ));
}

#[gpui::test]
fn a_refused_game_deletion_stays_on_the_sheet(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.answer(Answer::Refuse);
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.asterie, Tab::Games)
    );
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie n’a pas été supprimé\u{a0}: la demande n’a pas pu être enregistrée.")
    );
    let more = more(&fixture, cx);
    assert!(fixture.focused(cx, &more));
}

#[gpui::test]
fn a_refused_merge_says_so(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.answer(Answer::Refuse);
    click(cx, "game-more");
    click(cx, "menu-merge");
    key(cx, "enter");
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.asterie, Tab::Games)
    );
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some(
            "Astérie n’a pas été fusionné avec Orbite basse\u{a0}: la demande n’a pas pu être \
             enregistrée."
        )
    );
}

#[gpui::test]
fn a_refused_split_says_so(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open_with(cx, |store, games| {
        store.merge_games(games.coeur, games.asterie).unwrap();
    });
    fixture.answer(Answer::Refuse);
    click(cx, "game-more");
    click(cx, split_entry(games.coeur));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some(
            "Cœur de pierre est resté fusionné avec Astérie\u{a0}: la demande n’a pas pu être \
             enregistrée."
        )
    );
}

/// Un double clic sur « … » ouvre le menu sans le refermer ; sur « Supprimer
/// la session », il ne supprime qu'une session et n'ouvre rien d'autre.
#[gpui::test]
fn a_double_click_decides_once(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    double_click(cx, "game-more");
    assert!(menu_open(cx), "le second clic ne referme pas le menu");
    key(cx, "escape");
    let all = rows(&fixture, cx);
    double_click(cx, selector("game-session-more", all[0]));
    assert!(menu_open(cx));
    double_click(cx, "menu-delete-session");
    assert_eq!(fixture.asked().len(), 1, "{:?}", fixture.asked());
    assert_eq!(rows(&fixture, cx), [all[1], all[2]]);
    assert!(!menu_open(cx));
    assert_eq!(renaming(&fixture, cx), None);
}

/// Ctrl+Z défait la suppression même depuis le champ du nom ; la frappe
/// reste.
#[gpui::test]
fn the_undo_key_works_from_the_rename_field(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    click(cx, "menu-delete-session");
    assert_eq!(rows(&fixture, cx).len(), 2);
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    cx.simulate_input("Astéroïde");
    fixture.ctrl_z(cx);
    assert_eq!(rows(&fixture, cx), all);
    assert_eq!(fixture.message(cx), None);
    // La frappe reste : la touche a servi au message.
    assert_eq!(renaming(&fixture, cx).as_deref(), Some("Astéroïde"));
}

/// La fiche est relue à `data_changed` : une session supprimée ailleurs
/// ferme le menu ouvert sur elle, le focus rendu au « … » de l'en-tête.
#[gpui::test]
fn a_menu_on_a_session_gone_elsewhere_closes(cx: &mut TestAppContext) {
    let (mut fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    assert!(menu_open(cx));
    fixture.store.delete_session(all[0], 0).unwrap();
    fixture.data_changed(cx);
    assert!(!menu_open(cx));
    assert_eq!(rows(&fixture, cx), [all[1], all[2]]);
    let more = more(&fixture, cx);
    assert!(fixture.focused(cx, &more));
}

/// « Ce n'est pas un jeu » : Jeux ne le montre plus dès l'écart, et le
/// focus va à la ligne qui prend sa place.
#[gpui::test]
fn a_game_marked_not_a_game_leaves_games_at_once(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let list = fixture.games(cx);
    let before = list.read_with(cx, |list, _| list.names_for_test());
    let at = before.iter().position(|name| name == ASTERIE).unwrap();
    click(cx, "game-more");
    click(cx, "menu-not-game");
    let after = list.read_with(cx, |list, _| list.names_for_test());
    assert!(!after.contains(&ASTERIE.to_owned()), "{after:?}");
    let in_place = &after[at.min(after.len() - 1)];
    let row = list
        .read_with(cx, |list, _| list.row_focus_for_test(in_place))
        .unwrap();
    assert!(fixture.focused(cx, &row), "{in_place} prend sa place");
}

/// La réponse à « Supprimer le jeu » arrive quand une autre fiche est
/// ouverte : elle parle du jeu supprimé, propose de l'annuler, et laisse
/// l'autre fiche à l'écran.
#[gpui::test]
fn a_late_answer_speaks_of_its_own_game(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.late("delete_game", Duration::from_secs(2));
    click(cx, "game-more");
    click(cx, "menu-delete");
    fixture.open_screen(cx, Screen::Game(games.orbite, Tab::Games));
    wait(Duration::from_secs(3), cx);
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.orbite, Tab::Games)
    );
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie supprimé avec son historique. Il sera de nouveau suivi s’il est relancé.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
    assert_eq!(title(&fixture, cx), ORBITE);
}

/// Un renommage dont la réponse arrive sur une autre fiche n'est pas pris
/// pour un refus.
#[gpui::test]
fn a_late_rename_is_not_a_refusal(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.late("rename_game", Duration::from_secs(2));
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    cx.simulate_input("Astéroïde");
    key(cx, "enter");
    fixture.open_screen(cx, Screen::Game(games.orbite, Tab::Games));
    wait(Duration::from_secs(3), cx);
    assert_eq!(fixture.message(cx), None);
    assert_eq!(title(&fixture, cx), ORBITE);
    fixture.open_screen(cx, Screen::Game(games.asterie, Tab::Games));
    assert_eq!(title(&fixture, cx), "Astéroïde");
}

/// `data_changed` arrive avant la réponse : la fiche attend la réponse
/// pour savoir où aller. Une fusion mène au jeu gardé, une suppression à
/// Jeux, « Annuler » à l'appui.
#[gpui::test]
fn data_changed_before_the_answer_waits_for_it(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.late("merge_games", Duration::from_secs(2));
    click(cx, "game-more");
    click(cx, "menu-merge");
    key(cx, "enter");
    fixture.data_changed(cx);
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.asterie, Tab::Games),
        "la fiche attend la réponse"
    );
    wait(Duration::from_secs(3), cx);
    assert_eq!(
        fixture.screen_shown(cx),
        Screen::Game(games.orbite, Tab::Games)
    );
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie fusionné avec Orbite basse.")
    );

    fixture.late("delete_game", Duration::from_secs(2));
    click(cx, "game-more");
    click(cx, "menu-delete");
    fixture.data_changed(cx);
    wait(Duration::from_secs(3), cx);
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("2\u{a0}modifications effectuées.")
    );
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
}

/// L'agent supprime, puis la base devient illisible : sa réponse suffit.
/// Le message propose d'annuler, la ligne ne revient pas.
#[gpui::test]
fn an_unreadable_base_does_not_lose_a_success(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    fixture.answer(Answer::ApplyThenUnreadable);
    click(cx, selector("game-session-more", all[0]));
    click(cx, "menu-delete-session");
    assert_eq!(rows(&fixture, cx), [all[1], all[2]]);
    assert_eq!(fixture.message(cx).as_deref(), Some("Session supprimée."));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
}

/// Même chose pour « Supprimer le jeu » : retour à Jeux, « Annuler » à
/// l'appui.
#[gpui::test]
fn an_unreadable_base_does_not_lose_a_deleted_game(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    fixture.answer(Answer::ApplyThenUnreadable);
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Annuler"));
}

/// « Annuler », du bouton du message : le focus va à la session rendue.
#[gpui::test]
fn undo_from_the_message_button_focuses_the_restored_session(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[1]));
    click(cx, "menu-delete-session");
    fixture.press_message_button(cx);
    redraw(cx);
    assert_eq!(rows(&fixture, cx), all);
    let restored = session_more(&fixture, cx, all[1]);
    assert!(fixture.focused(cx, &restored));
}

/// Renommer de nouveau avant la réponse : le champ part du nom envoyé.
#[gpui::test]
fn renaming_again_starts_from_the_name_sent(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    fixture.late("rename_game", Duration::from_secs(2));
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    cx.simulate_input("Astéroïde");
    key(cx, "enter");
    fixture.press_button(cx, &pencil);
    assert_eq!(renaming(&fixture, cx).as_deref(), Some("Astéroïde"));
}

/// Trois renommages avant la première réponse : chaque réponse n'efface que
/// son nom, et la fiche garde le dernier, même quand il reprend le premier.
#[gpui::test]
fn an_answer_does_not_clear_a_newer_name(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    fixture.late("rename_game", Duration::from_secs(2));
    let pencil = pencil(&fixture, cx);
    for name in ["Astéroïde", "Comète", "Astéroïde"] {
        fixture.press_button(cx, &pencil);
        cx.simulate_input(name);
        key(cx, "enter");
    }
    for answered in 1..=3 {
        wait(Duration::from_secs(2), cx);
        assert_eq!(fixture.asked().len(), answered);
        assert_eq!(title(&fixture, cx), "Astéroïde", "réponse {answered}");
    }
    assert_eq!(fixture.message(cx), None);
}

/// Tant que l'agent n'a pas répondu au renommage, « Fusionner avec… » et
/// la suppression prennent au clic le nom envoyé, comme l'en-tête. Le
/// message de la suppression, qui part après le renommage, le reprend.
#[gpui::test]
fn a_pending_name_is_the_one_corrections_speak_of(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    fixture.late("rename_game", Duration::from_secs(2));
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    cx.simulate_input("Astéroïde");
    key(cx, "enter");
    click(cx, "game-more");
    click(cx, "menu-merge");
    let picker = read(&fixture, cx, |sheet| match sheet.floating.popup() {
        Some(Popup::Merge(picker)) => Some(picker.clone()),
        _ => None,
    })
    .unwrap();
    let source = picker.read_with(cx, |picker, _| picker.source_for_test().to_owned());
    assert_eq!(source, "Astéroïde");
    key(cx, "escape");
    key(cx, "escape");
    click(cx, "game-more");
    click(cx, "menu-delete");
    wait(Duration::from_secs(2), cx);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astéroïde supprimé avec son historique. Il sera de nouveau suivi s’il est relancé.")
    );
}

/// Deux jeux supprimés dans le délai, dont celui qui tourne : le message
/// ne lui promet pas d'être de nouveau suivi.
#[gpui::test]
fn deleting_the_running_game_among_others_says_it_restarts(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.playing(cx, games.asterie, ASTERIE);
    click(cx, "game-more");
    click(cx, "menu-delete");
    fixture.open_screen(cx, Screen::Game(games.orbite, Tab::Games));
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some(
            "2\u{a0}jeux supprimés avec leur historique. Celui qui tourne repart de zéro\u{a0}; \
             les autres seront de nouveau suivis s’ils sont relancés."
        )
    );
}

/// « Tout annuler » à la fin du délai de la plus ancienne, l'agent lent à
/// répondre : le jeton le plus ancien part le premier, sans attendre les
/// autres, et la plus ancienne revient aussi.
#[gpui::test]
fn undo_all_does_not_let_the_oldest_expire_behind_the_others(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    click(cx, "menu-delete-session");
    wait(Duration::from_secs(5), cx);
    click(cx, selector("game-session-more", all[1]));
    click(cx, "menu-delete-session");
    wait(Duration::from_millis(500), cx);
    fixture.late("undo", Duration::from_millis(1_500));
    fixture.ctrl_z(cx);
    wait(Duration::from_secs(4), cx);
    assert_eq!(rows(&fixture, cx), all, "{:?}", fixture.message(cx));
}

/// Une session supprimée, puis sa fiche fusionnée : « Tout annuler » relit
/// la session une fois la fusion défaite, et ne la dit pas restée supprimée.
#[gpui::test]
fn undo_all_reads_a_deleted_session_after_undoing_the_later_merge(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    let all = rows(&fixture, cx);
    click(cx, selector("game-session-more", all[0]));
    click(cx, "menu-delete-session");
    click(cx, "game-more");
    click(cx, "menu-merge");
    cx.simulate_input("orb");
    redraw(cx);
    key(cx, "enter");
    assert!(matches!(
        fixture.asked().last(),
        Some(UiMessage::MergeGames { source_id, target_id, .. })
            if *source_id == games.asterie && *target_id == games.orbite
    ));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    assert_eq!(fixture.message(cx), None, "tout a été défait");
    fixture.open_screen(cx, Screen::Game(games.asterie, Tab::Games));
    assert_eq!(rows(&fixture, cx), all);
}

/// La session d'un jeu absorbé supprimée, puis ce jeu séparé : « Tout
/// annuler » ne dit pas la session restée supprimée.
#[gpui::test]
fn undo_all_reads_a_deleted_session_after_undoing_the_later_split(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open_with(cx, |store, games| {
        store.merge_games(games.coeur, games.asterie).unwrap();
    });
    let all = rows(&fixture, cx);
    let coeur = *all.last().unwrap();
    click(cx, selector("game-session-more", coeur));
    click(cx, "menu-delete-session");
    click(cx, "game-more");
    click(cx, split_entry(games.coeur));
    assert_eq!(fixture.message_button(cx).as_deref(), Some("Tout annuler"));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    assert_eq!(fixture.message(cx), None, "tout a été défait");
    assert_eq!(rows(&fixture, cx), all);
}

/// Deux sessions supprimées, l'annulation refusée : le message les compte.
#[gpui::test]
fn sessions_that_stay_deleted_are_counted(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    let all = rows(&fixture, cx);
    for id in [all[0], all[1]] {
        click(cx, selector("game-session-more", id));
        click(cx, "menu-delete-session");
    }
    fixture.answer(Answer::Refuse);
    fixture.ctrl_z(cx);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("2\u{a0}sessions sont restées supprimées\u{a0}: l’annulation n’a pas abouti.")
    );
}

/// Le seul jeu supprimé, Jeux n'a plus de ligne où mettre le focus : il va
/// à l'onglet, visible, et non dans la fiche cachée. De même au retour à
/// l'Accueil, qui n'a pas de ligne du jeu.
#[gpui::test]
fn without_a_row_to_land_on_the_focus_goes_to_the_tab(cx: &mut TestAppContext) {
    let mut only = None;
    let (fixture, cx) = Fixture::open(cx, Screen::Tab(Tab::Games), |store| {
        only = Some(game(store, ASTERIE, &[("2026-12-01", 60)]));
    });
    fixture.open_screen(cx, Screen::Game(only.unwrap(), Tab::Games));
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Games));
    let tab = fixture
        .shell
        .read_with(cx, |shell, _| shell.tab_focus(Tab::Games).clone());
    assert!(fixture.focused(cx, &tab));
}

#[gpui::test]
fn back_at_home_the_focus_goes_to_the_tab(cx: &mut TestAppContext) {
    let (fixture, cx, games) = open(cx);
    fixture.open_screen(cx, Screen::Game(games.orbite, Tab::Home));
    click(cx, "game-more");
    click(cx, "menu-delete");
    assert_eq!(fixture.screen_shown(cx), Screen::Tab(Tab::Home));
    let tab = fixture
        .shell
        .read_with(cx, |shell, _| shell.tab_focus(Tab::Home).clone());
    assert!(fixture.focused(cx, &tab));
}

/// Renommer ne fait rien bouger : le champ prend la place du nom, le
/// libellé se pose 4 px au-dessus du champ, hors du flux. Le champ déborde
/// du nom de pixels entiers : d'une fraction, ce qui suit s'arrondirait
/// autrement selon la hauteur de la fiche et descendrait d'un pixel.
#[gpui::test]
fn renaming_moves_nothing_below(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open(cx);
    redraw(cx);
    let before = cx.debug_bounds("game-meta").unwrap();
    let name = cx.debug_bounds("game-name").unwrap();
    let pencil = pencil(&fixture, cx);
    fixture.press_button(cx, &pencil);
    redraw(cx);
    let during = cx.debug_bounds("game-meta").unwrap();
    assert_eq!(during.origin, before.origin);
    let slot = cx.debug_bounds("game-rename-slot").unwrap();
    let label = cx.debug_bounds("game-rename-label").unwrap();
    let field = cx.debug_bounds("game-rename-field").unwrap();
    assert_eq!(field.size.height, gpui::px(36.));
    assert_eq!(label.bottom() + gpui::px(4.), field.top());
    let whole = |length: gpui::Pixels| f32::from(length).fract() == 0.;
    assert!(whole(name.top() - slot.top()), "{name:?} {slot:?}");
    assert!(whole(slot.bottom() - name.bottom()), "{name:?} {slot:?}");
}

/// Les amis suivent leurs sessions : supprimer la seule jouée avec eux
/// retire le bloc, l'annuler le ramène (specs/002-amis-de-jeu).
#[gpui::test]
fn the_friends_block_follows_the_sessions(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open_with(cx, |store, games| {
        let last: i64 = store
            .connection()
            .query_row(
                "SELECT id FROM session WHERE origin_game_id = ?1 ORDER BY started_at DESC",
                [games.asterie.0],
                |row| row.get(0),
            )
            .unwrap();
        let reading = Reading {
            app: 1,
            placed: true,
            friends: vec![Friend {
                external_id: "9".into(),
                name: "Ada".into(),
                tie: Tie::Together,
            }],
        };
        store
            .add_friends(SessionId(last), &reading, 60_000)
            .unwrap();
    });
    let shown = |cx: &mut VisualTestContext| {
        redraw(cx);
        (
            cx.debug_bounds("session-with").is_some(),
            cx.debug_bounds("game-friends").is_some(),
        )
    };
    assert_eq!(shown(cx), (true, true));
    let last = rows(&fixture, cx)[0];
    click(cx, selector("game-session-more", last));
    click(cx, "menu-delete-session");
    fixture.data_changed(cx);
    assert_eq!(shown(cx), (false, false));
    fixture.ctrl_z(cx);
    fixture.data_changed(cx);
    assert_eq!(shown(cx), (true, true));
}

/// Des amis de passage, dont rien ne dit qu'ils étaient dans la partie : le
/// bloc les montre, la session ne les nomme pas, et la liste se déplie
/// au-delà de cinq (specs/002-amis-de-jeu).
#[gpui::test]
fn friends_passing_by_name_no_session_and_the_list_unfolds(cx: &mut TestAppContext) {
    let (fixture, cx, _) = open_with(cx, |store, games| {
        let session: i64 = store
            .connection()
            .query_row(
                "SELECT id FROM session WHERE origin_game_id = ?1",
                [games.asterie.0],
                |row| row.get(0),
            )
            .unwrap();
        let friend = |n: u32| Friend {
            external_id: n.to_string(),
            name: format!("Ami {n}"),
            tie: Tie::Possible,
        };
        let reading = Reading {
            app: 1,
            placed: false,
            friends: (1..=7).map(friend).collect(),
        };
        store
            .add_friends(SessionId(session), &reading, 60_000)
            .unwrap();
    });
    redraw(cx);
    assert!(cx.debug_bounds("session-with").is_none());
    let folded = cx.debug_bounds("game-friends").unwrap().size.height;
    let expander = read(&fixture, cx, |sheet| sheet.friends_focus.clone());
    fixture.press_button(cx, &expander);
    redraw(cx);
    let unfolded = cx.debug_bounds("game-friends").unwrap().size.height;
    assert_eq!(unfolded / 7., folded / 5.);
}
