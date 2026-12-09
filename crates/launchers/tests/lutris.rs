//! Catalogue Lutris (T029) sur `tests/fixtures/lutris/pga.sql` (T028).

use std::path::PathBuf;
use std::time::Duration;

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;
use tdj_launchers::lutris::Lutris;
use tdj_launchers::{CatalogError, LauncherCatalog};

/// Une `pga.db` faite à partir du fixture, dans un dossier temporaire.
fn database(dir: &tempfile::TempDir) -> PathBuf {
    let sql = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/lutris/pga.sql");
    let path = dir.path().join("pga.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(&std::fs::read_to_string(sql).unwrap())
        .unwrap();
    path
}

#[test]
fn installed_games_but_not_those_of_steam() {
    let dir = tempfile::tempdir().unwrap();
    let games = Lutris::new(vec![database(&dir)]).installed_games().unwrap();
    let forge = PathBuf::from("/home/joueur/Games/forge-lointaine");
    let brumes = PathBuf::from("/home/joueur/Games/brumes-de-givre");
    assert_eq!(
        games,
        [
            InstalledGame {
                launcher: Launcher::Lutris,
                external_id: "forge-lointaine".to_owned(),
                name: "Forge Lointaine".to_owned(),
                install_dirs: vec![forge.clone()],
                executables: vec![forge.join("forge.x86_64")],
            },
            InstalledGame {
                launcher: Launcher::Lutris,
                external_id: "brumes-de-givre".to_owned(),
                name: "Brumes de Givre".to_owned(),
                install_dirs: vec![brumes.clone()],
                executables: vec![brumes.join("drive_c/Program Files/Brumes/brumes.exe")],
            },
            InstalledGame {
                launcher: Launcher::Lutris,
                external_id: "carte-mystere".to_owned(),
                name: "Carte Mystère".to_owned(),
                install_dirs: Vec::new(),
                executables: vec![PathBuf::from("/opt/carte-mystere/carte")],
            },
        ]
    );
}

#[test]
fn playtime_in_hours_of_installed_games() {
    let dir = tempfile::tempdir().unwrap();
    let times = Lutris::new(vec![database(&dir)]).prior_playtime().unwrap();
    assert_eq!(
        times,
        [
            PriorPlaytime {
                launcher: Launcher::Lutris,
                external_id: "forge-lointaine".to_owned(),
                total: Duration::from_secs(45_000),
            },
            PriorPlaytime {
                launcher: Launcher::Lutris,
                external_id: "brumes-de-givre".to_owned(),
                total: Duration::from_secs(900),
            },
        ]
    );
}

#[test]
fn a_game_in_two_databases_counts_once() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let lutris = Lutris::new(vec![database(&first), database(&second)]);
    assert_eq!(lutris.installed_games().unwrap().len(), 3);
}

#[test]
fn without_its_database_lutris_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let lutris = Lutris::new(vec![dir.path().join("pga.db")]);
    assert!(matches!(
        lutris.installed_games(),
        Err(CatalogError::NotInstalled)
    ));
}

#[test]
fn a_damaged_database_is_a_format_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pga.db");
    std::fs::write(&path, "pas une base SQLite").unwrap();
    let games = Lutris::new(vec![path]).installed_games();
    assert!(matches!(games, Err(CatalogError::Format { .. })));
}
