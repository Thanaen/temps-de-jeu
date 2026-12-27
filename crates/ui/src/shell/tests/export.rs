//! « Exporter l'historique » des Réglages (FR-031, T071).

use std::fs;

use super::*;
use tdj_store::Format;

fn open_settings(fixture: &Fixture, cx: &mut VisualTestContext) {
    fixture.shell.update_in(cx, |shell, window, cx| {
        shell.select(Tab::Settings, window, cx)
    });
    cx.run_until_parked();
}

/// Tab jusqu'au bouton du format, au plus 12 fois.
fn reach(fixture: &Fixture, cx: &mut VisualTestContext, format: Format) -> bool {
    let handle = fixture.shell.read_with(cx, |shell, cx| {
        shell.settings.read(cx).exporter().focus(format).clone()
    });
    for _ in 0..12 {
        cx.simulate_keystrokes("tab");
        if cx.update(|window, _| handle.is_focused(window)) {
            return true;
        }
    }
    false
}

/// Le bouton du format atteint au clavier, puis pressé.
fn press_export(fixture: &Fixture, cx: &mut VisualTestContext, format: Format) {
    assert!(
        reach(fixture, cx, format),
        "Tab n'atteint pas le bouton {format:?}"
    );
    press(cx, "enter");
    cx.run_until_parked();
}

/// Le dossier choisi dans le sélecteur ; `None` : fermé sans choix.
fn choose(cx: &mut VisualTestContext, folder: Option<&Path>) {
    assert!(
        cx.did_prompt_for_paths(),
        "le sélecteur de dossier est ouvert"
    );
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        assert_eq!(options.prompt.as_deref(), Some("Exporter ici"));
        folder.map(|folder| vec![folder.to_path_buf()])
    });
    cx.run_until_parked();
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[gpui::test]
fn without_a_game_there_is_nothing_to_export(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx, SATURDAY_EVENING);
    open_settings(&fixture, cx);
    // Ni au clavier : les boutons sortent de l'ordre de tabulation…
    assert!(!reach(&fixture, cx, Format::Csv));
    // … ni à la souris.
    let csv = cx.debug_bounds("settings-export-csv").unwrap();
    cx.simulate_click(csv.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn the_buttons_wake_up_once_a_game_is_there(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    open_settings(&fixture, cx);
    assert!(!reach(&fixture, cx, Format::Json));
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    fixture.send(cx, FeedEvent::DataChanged);
    assert!(reach(&fixture, cx, Format::Json));
}

#[gpui::test]
fn json_lands_in_the_chosen_folder(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    let folder = tempfile::tempdir().unwrap();
    press_export(&fixture, cx, Format::Json);
    choose(cx, Some(folder.path()));
    assert_eq!(names(folder.path()), ["temps-de-jeu.json"]);
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(folder.path().join("temps-de-jeu.json")).unwrap())
            .unwrap();
    assert_eq!(json["exported_at"], "2026-12-05T21:36:00+00:00");
    assert_eq!(json["games"][0]["name"], "Astérie");
    assert_eq!(json["sessions"][0]["active_seconds"], 3600);
    let folder_name = folder.path().file_name().unwrap().to_string_lossy();
    assert_eq!(
        message(&fixture, cx),
        Some(format!(
            "Historique exporté dans {folder_name}\u{a0}: temps-de-jeu.json."
        ))
    );
}

/// Un export ne remplace jamais un fichier : les deux CSV prennent ensemble
/// le numéro suivant.
#[gpui::test]
fn csv_never_replaces_a_file(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    let folder = tempfile::tempdir().unwrap();
    fs::write(
        folder.path().join("temps-de-jeu-temps-anterieur.csv"),
        "à garder",
    )
    .unwrap();
    press_export(&fixture, cx, Format::Csv);
    choose(cx, Some(folder.path()));
    assert_eq!(
        names(folder.path()),
        [
            "temps-de-jeu-sessions (2).csv",
            "temps-de-jeu-temps-anterieur (2).csv",
            "temps-de-jeu-temps-anterieur.csv",
        ]
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("temps-de-jeu-temps-anterieur.csv")).unwrap(),
        "à garder"
    );
    let sessions = fs::read_to_string(folder.path().join("temps-de-jeu-sessions (2).csv")).unwrap();
    assert!(sessions.contains("\r\nAstérie,2026-12-05T10:00:00+00:00,"));
    let folder_name = folder.path().file_name().unwrap().to_string_lossy();
    assert_eq!(
        message(&fixture, cx),
        Some(format!(
            "Historique exporté dans {folder_name}\u{a0}: 2\u{a0}fichiers CSV."
        ))
    );
}

/// Fermé sans choix, le sélecteur ne laisse ni fichier ni message, et le
/// bouton répond de nouveau.
#[gpui::test]
fn a_closed_picker_leaves_nothing_behind(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    press_export(&fixture, cx, Format::Json);
    choose(cx, None);
    assert_eq!(message(&fixture, cx), None);
    press(cx, "enter");
    cx.run_until_parked();
    assert!(cx.did_prompt_for_paths());
}

/// Le sélecteur ouvert, un second appui n'en ouvre pas un autre.
#[gpui::test]
fn one_picker_at_a_time(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    press_export(&fixture, cx, Format::Json);
    press(cx, "enter");
    cx.run_until_parked();
    choose(cx, None);
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn a_folder_that_refuses_the_files_is_named(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    let parent = tempfile::tempdir().unwrap();
    let gone = parent.path().join("Disparu");
    press_export(&fixture, cx, Format::Csv);
    choose(cx, Some(&gone));
    assert!(!gone.exists());
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("L’historique n’a pas pu être écrit dans Disparu\u{a0}: rien n’a été exporté.")
    );
}

/// Tout effacé pendant que le sélecteur était ouvert : rien n'est écrit, et
/// le message le dit au lieu d'annoncer des fichiers vides.
#[gpui::test]
fn what_was_erased_meanwhile_is_not_exported(cx: &mut TestAppContext) {
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    open_settings(&fixture, cx);
    let folder = tempfile::tempdir().unwrap();
    press_export(&fixture, cx, Format::Json);
    fixture
        .store
        .connection()
        .execute("UPDATE game SET purge_after = 1", [])
        .unwrap();
    choose(cx, Some(folder.path()));
    assert!(names(folder.path()).is_empty());
    assert_eq!(
        message(&fixture, cx).as_deref(),
        Some("Rien à exporter pour l’instant.")
    );
}

/// Des amis vus : un troisième fichier les donne, et le message le compte.
#[gpui::test]
fn csv_counts_the_file_of_the_friends(cx: &mut TestAppContext) {
    use tdj_core::friends::{Friend, Reading, Tie};
    let (mut fixture, cx) = open(cx, SATURDAY_EVENING);
    fixture.play("Astérie", "2026-12-05", 3_600_000);
    let session: i64 = fixture
        .store
        .connection()
        .query_row("SELECT id FROM session", [], |row| row.get(0))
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
    fixture
        .store
        .add_friends(tdj_core::model::SessionId(session), &reading, 60_000)
        .unwrap();
    open_settings(&fixture, cx);
    let folder = tempfile::tempdir().unwrap();
    press_export(&fixture, cx, Format::Csv);
    choose(cx, Some(folder.path()));
    assert_eq!(
        names(folder.path()),
        [
            "temps-de-jeu-amis.csv",
            "temps-de-jeu-sessions.csv",
            "temps-de-jeu-temps-anterieur.csv",
        ]
    );
    let folder_name = folder.path().file_name().unwrap().to_string_lossy();
    assert_eq!(
        message(&fixture, cx),
        Some(format!(
            "Historique exporté dans {folder_name}\u{a0}: 3\u{a0}fichiers CSV."
        ))
    );
}
