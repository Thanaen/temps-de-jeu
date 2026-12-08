use std::sync::{Arc, Mutex};

use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::Launcher;
use tdj_core::testing::process;
use tdj_launchers::CatalogError;

use super::*;

const NOW: Timestamp = Timestamp(1_765_000_000_000);

/// Catalogue Steam dont on change le contenu en cours de route.
#[derive(Clone, Default)]
struct FakeSteam(Arc<Mutex<Vec<InstalledGame>>>);

impl LauncherCatalog for FakeSteam {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

fn hades_on_steam() -> InstalledGame {
    InstalledGame {
        launcher: Launcher::Steam,
        external_id: "1145360".into(),
        name: "Hades".into(),
        install_dirs: vec!["/jeux/steamapps/common/Hades".into()],
        executables: Vec::new(),
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    recognizer: Recognizer,
}

impl Fixture {
    fn new(catalogs: Vec<Box<dyn LauncherCatalog>>) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let recognizer = Recognizer::new(catalogs, Monotonic(Duration::ZERO));
        Fixture {
            _dir: dir,
            store,
            recognizer,
        }
    }

    fn key(&mut self, info: &ProcessInfo, fullscreen_for: Duration) -> Option<ProgramKey> {
        self.recognizer
            .key_for(&mut self.store, info, fullscreen_for, NOW)
    }

    fn count(&self, table: &str) -> i64 {
        self.store
            .connection()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

const NO_FULLSCREEN: Duration = Duration::ZERO;
const LONG: Duration = Duration::from_secs(3 * 60);

#[test]
fn a_catalog_game_is_tracked_and_written_once() {
    let mut fx = Fixture::new(Vec::new());
    let hades = process(1, "C:/Jeux/Hades/Hades.exe");
    let key = fx.key(&hades, NO_FULLSCREEN).unwrap();
    assert_eq!(key, "c:/jeux/hades/hades.exe");
    let tracked = fx.recognizer.tracked(&key).unwrap().clone();
    assert_eq!(tracked.detection, Detection::Catalog);
    assert!(tracked.game.is_some());
    assert!(fx.recognizer.take_wrote());

    // Un second sondage ne réécrit rien.
    assert_eq!(fx.key(&hades, NO_FULLSCREEN), Some(key));
    assert!(!fx.recognizer.take_wrote());
    assert_eq!((fx.count("program"), fx.count("game")), (1, 1));
    let name: String = fx
        .store
        .connection()
        .query_row("SELECT display_name FROM program", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Hades");
}

#[test]
fn a_launcher_game_wins_over_the_catalog_and_keeps_one_game() {
    let steam = FakeSteam::default();
    steam.0.lock().unwrap().push(hades_on_steam());
    let mut fx = Fixture::new(vec![Box::new(steam)]);
    let mut under_steam = process(1, "/jeux/steamapps/common/Hades/Hades.exe");
    under_steam.steam_app_id = Some(1145360);
    let key = fx.key(&under_steam, NO_FULLSCREEN).unwrap();
    assert_eq!(key, "steam:1145360");
    let steam_game = fx.recognizer.tracked(&key).unwrap().clone();
    assert_eq!(steam_game.detection, Detection::Launcher(Launcher::Steam));

    // Le même jeu lancé hors de Steam rejoint le jeu Steam, par son nom.
    let copy = process(2, "C:/Copie/Hades.exe");
    let copy_key = fx.key(&copy, NO_FULLSCREEN).unwrap();
    assert_eq!(
        fx.recognizer.tracked(&copy_key).unwrap().game,
        steam_game.game
    );
    assert_eq!(fx.count("game"), 1);
    assert_eq!(fx.count("program"), 2);
}

#[test]
fn excluded_and_dismissed_programs_are_never_tracked() {
    let mut fx = Fixture::new(Vec::new());
    let chrome = process(1, "C:/Program Files/Google/Chrome/chrome.exe");
    assert_eq!(fx.key(&chrome, NO_FULLSCREEN), None);
    // Un navigateur reste écarté, même en plein écran depuis longtemps.
    assert_eq!(fx.key(&chrome, LONG), None);
    assert_eq!((fx.count("program"), fx.count("game")), (0, 0));

    let dismissed = fx
        .store
        .find_or_create_program("/opt/x/x.bin", "x", None)
        .unwrap();
    fx.store
        .connection()
        .execute(
            "UPDATE program SET state = 'dismissed' WHERE id = ?1",
            [dismissed.id.0],
        )
        .unwrap();
    // Même avec un indice de jeu, « pas un jeu » l'emporte.
    let mut wine = process(2, "/opt/x/x.bin");
    wine.runs_under_wine = true;
    assert_eq!(fx.key(&wine, LONG), None);
    assert!(!fx.recognizer.take_wrote());
}

#[test]
fn an_unknown_program_writes_nothing_until_fullscreen_lasts() {
    let mut fx = Fixture::new(Vec::new());
    let tool = process(1, "/opt/outil/outil");
    assert_eq!(fx.key(&tool, NO_FULLSCREEN), None);
    assert_eq!(
        fx.key(&tool, FULLSCREEN_HINT - Duration::from_secs(1)),
        None
    );
    assert_eq!((fx.count("program"), fx.count("game")), (0, 0));
    assert!(!fx.recognizer.take_wrote());

    let key = fx.key(&tool, FULLSCREEN_HINT).unwrap();
    let tracked = fx.recognizer.tracked(&key).unwrap();
    assert_eq!(tracked.detection, Detection::Heuristic);
    assert_eq!(tracked.game, None);
    assert_eq!(fx.count("program"), 1);
    assert_eq!(fx.store.unrecognized_pending().unwrap(), 1);
    assert!(fx.recognizer.take_wrote());
}

#[test]
fn siblings_of_the_executable_are_read_once_for_hints() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("UnityPlayer.dll"), b"").unwrap();
    let exe = dir.path().join("jeu.exe");
    let mut fx = Fixture::new(Vec::new());
    let key = fx.key(&process(1, exe.to_str().unwrap()), NO_FULLSCREEN);
    let tracked = fx.recognizer.tracked(key.as_deref().unwrap()).unwrap();
    assert_eq!(
        (tracked.game, tracked.detection),
        (None, Detection::Heuristic)
    );
    assert_eq!(fx.count("game"), 0);
}

#[test]
fn a_user_correction_is_followed_and_tagged() {
    let mut fx = Fixture::new(Vec::new());
    let game = fx
        .store
        .game_for_title(
            &tdj_core::identity::Title {
                name: "Mon jeu".into(),
                source: tdj_core::model::SourceKind::Manual,
                external_id: "m".into(),
            },
            0,
        )
        .unwrap();
    let program = fx
        .store
        .find_or_create_program("/opt/x/x.bin", "x", Some(game))
        .unwrap();
    fx.store
        .connection()
        .execute(
            "UPDATE program SET decided_by_user = 1 WHERE id = ?1",
            [program.id.0],
        )
        .unwrap();
    let key = fx.key(&process(1, "/opt/x/x.bin"), NO_FULLSCREEN).unwrap();
    assert_eq!(
        fx.recognizer.tracked(&key),
        Some(&Tracked {
            program: program.id,
            game: Some(game),
            detection: Detection::User
        })
    );
    assert!(!fx.recognizer.take_wrote());
}

#[test]
fn a_catalog_refresh_reexamines_pending_programs_only() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    let mut hades = process(1, "/jeux/steamapps/common/Hades/Hades2");
    hades.steam_app_id = Some(1145360);
    // Inconnu de Steam pour l'instant : en attente, rien d'écrit.
    assert_eq!(fx.key(&hades, NO_FULLSCREEN), None);

    steam.0.lock().unwrap().push(hades_on_steam());
    // Avant l'échéance, le catalogue n'est pas relu.
    fx.recognizer
        .refresh_if_due(Monotonic(Duration::from_secs(14 * 60)));
    assert_eq!(fx.key(&hades, NO_FULLSCREEN), None);

    fx.recognizer
        .refresh_if_due(Monotonic(Duration::from_secs(15 * 60)));
    assert_eq!(
        fx.key(&hades, NO_FULLSCREEN).as_deref(),
        Some("steam:1145360")
    );
}

#[test]
fn display_names_keep_their_case() {
    let name = |path: &str| display_name(Path::new(path), "id");
    assert_eq!(name("C:/Jeux/Hades/Hades.exe"), "Hades");
    assert_eq!(name("/opt/Factorio/bin/factorio"), "factorio");
    assert_eq!(
        name("/Applications/Hades.app/Contents/MacOS/Hades"),
        "Hades"
    );
}
