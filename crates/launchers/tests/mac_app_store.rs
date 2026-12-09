//! Catalogue App Store (T029) sur `tests/fixtures/mac_app_store/` (T028).

use std::fs;
use std::path::{Path, PathBuf};

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;
use tdj_launchers::mac_app_store::MacAppStore;
use tdj_launchers::{CatalogError, LauncherCatalog};

/// Une application `name.app` avec l'`Info.plist` du fixture, et un reçu de
/// l'App Store si `receipt`.
fn app(folder: &Path, name: &str, plist: &str, receipt: bool) -> PathBuf {
    let fixtures =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/mac_app_store");
    let app = folder.join(format!("{name}.app"));
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::copy(fixtures.join(plist), contents.join("Info.plist")).unwrap();
    if receipt {
        fs::create_dir_all(contents.join("_MASReceipt")).unwrap();
        fs::write(contents.join("_MASReceipt/receipt"), b"recu").unwrap();
    }
    app
}

#[test]
fn games_bought_on_the_app_store() {
    let dir = tempfile::tempdir().unwrap();
    let game = app(dir.path(), "Les Îles Pliées", "game-Info.plist", true);
    app(dir.path(), "Carnet", "app-Info.plist", true);
    app(dir.path(), "Îles copiées", "game-Info.plist", false);
    let games = MacAppStore::new(vec![dir.path().to_owned()])
        .installed_games()
        .unwrap();
    assert_eq!(
        games,
        [InstalledGame {
            launcher: Launcher::MacAppStore,
            external_id: "org.exemple.ilespliees".to_owned(),
            name: "Les Îles Pliées".to_owned(),
            install_dirs: vec![game.clone()],
            executables: vec![game.join("Contents/MacOS/IlesPliees")],
        }]
    );
}

#[test]
fn without_games_the_app_store_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    app(dir.path(), "Carnet", "app-Info.plist", true);
    let games = MacAppStore::new(vec![dir.path().to_owned()]).installed_games();
    assert!(matches!(games, Err(CatalogError::NotInstalled)));
}
