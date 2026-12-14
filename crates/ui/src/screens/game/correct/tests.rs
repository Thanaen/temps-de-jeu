//! Le menu Corriger de la fiche, dans la vraie fenêtre : chaque entrée
//! passe par l'agent de `screens::testing`, qui écrit dans la base comme
//! le vrai, et la fiche dit ce qui a eu lieu.

use gpui::{
    FocusHandle, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext,
};
use tdj_core::identity::Title;
use tdj_core::model::{GameId, Launcher, SessionId, SourceKind};
use tdj_core::protocol::{NotGameTarget, UiMessage};
use tdj_store::Store;

use super::Popup;
use crate::screens::game::GameSheet;
use crate::screens::testing::{Answer, Fixture, played, press, redraw};
use crate::tab::{Screen, Tab};

const ASTERIE: &str = "Astérie";
const ORBITE: &str = "Orbite basse";
const COEUR: &str = "Cœur de pierre";

/// Un jeu nommé `name`, marqué jeu depuis la liste des non reconnus, et ses
/// sessions closes : (jour, minutes actives).
fn game(store: &mut Store, name: &str, sessions: &[(&str, i64)]) -> GameId {
    let program = played(store, name, sessions);
    store.mark_game(program, None, 0).unwrap();
    store
        .connection()
        .query_row(
            "SELECT game_id FROM program WHERE id = ?1",
            [program.0],
            |row| row.get(0),
        )
        .map(GameId)
        .unwrap()
}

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
    read(fixture, cx, |sheet| {
        sheet
            .pending_name
            .clone()
            .unwrap_or_else(|| sheet.detail_for_test().expect("fiche lue").name.clone())
    })
}

/// Les sessions dont la ligne est dessinée, la plus récente en premier.
fn rows(fixture: &Fixture, cx: &mut VisualTestContext) -> Vec<SessionId> {
    let ids: Vec<SessionId> = read(fixture, cx, |sheet| {
        sheet
            .detail_for_test()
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
    read(fixture, cx, |sheet| sheet.session_focus[&id].clone())
}

/// Le rang de l'entrée du menu qui a le focus.
fn focused_entry(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<usize> {
    let items = read(fixture, cx, |sheet| sheet.item_focus.clone());
    cx.update(|window, _| items.iter().position(|item| item.is_focused(window)))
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

/// Un double clic de souris : le second clic arrive après que l'écran
/// s'est redessiné.
fn double_click(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} n'est pas dessiné"))
        .center();
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
        });
        redraw(cx);
    }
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
        sheet.renaming.as_ref().map(|r| r.state().clone())
    })?;
    Some(state.read_with(cx, |state, _| state.value().to_string()))
}

fn merge_names(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<Vec<String>> {
    read(fixture, cx, |sheet| match &sheet.popup {
        Some(Popup::Merge(merge)) => Some(merge.names_for_test()),
        _ => None,
    })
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
/// entrée ; les flèches et Tab passent d'une entrée à l'autre sans sortir ;
/// Échap le ferme et rend le focus au « … ».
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
    key(cx, "tab");
    assert_eq!(
        focused_entry(&fixture, cx),
        Some(0),
        "Tab reste dans le menu"
    );
    key(cx, "up");
    assert_eq!(focused_entry(&fixture, cx), Some(3));
    key(cx, "escape");
    assert!(!menu_open(cx));
    assert!(fixture.focused(cx, &more));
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
        sheet.detail_for_test().unwrap().absorbed.clone()
    });
    assert_eq!(absorbed.len(), 1);
    assert_eq!(absorbed[0].name, ASTERIE);
    assert_eq!(
        fixture.message(cx).as_deref(),
        Some("Astérie fusionné avec Cœur de pierre.")
    );
    // La fusion ne se défait que par « Séparer » : pas de bouton.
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
    let absorbed = read(&fixture, cx, |sheet| {
        sheet.detail_for_test().unwrap().absorbed.len()
    });
    assert_eq!(absorbed, 0);
    let more = more(&fixture, cx);
    assert!(fixture.focused(cx, &more));
    click(cx, "game-more");
    assert!(cx.debug_bounds(split).is_none());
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
        let detail = sheet.detail_for_test().unwrap();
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
