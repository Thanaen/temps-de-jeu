//! Catalogues lus dans le registre (T027), sur les exports `.reg` de
//! `tests/fixtures/`.

use std::path::PathBuf;

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;
use tdj_launchers::testing::RegFile;
use tdj_launchers::{battlenet, ea, gog, steam, ubisoft};

fn fixture(name: &str) -> RegFile {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    RegFile::parse(&text)
}

fn game(launcher: Launcher, id: &str, name: &str, dir: &str) -> InstalledGame {
    InstalledGame {
        launcher,
        external_id: id.to_owned(),
        name: name.to_owned(),
        install_dirs: vec![PathBuf::from(dir)],
        executables: Vec::new(),
    }
}

#[test]
fn gog_games_but_not_their_extras() {
    assert_eq!(
        gog::games(&fixture("gog/games.reg")),
        [InstalledGame {
            executables: vec![PathBuf::from(
                r"D:\GOG Games\Planete Lointaine\bin\planete.exe"
            )],
            ..game(
                Launcher::Gog,
                "1207658924",
                "Planète Lointaine",
                r"D:\GOG Games\Planete Lointaine"
            )
        }]
    );
}

#[test]
fn battlenet_games_by_their_blizzard_id() {
    assert_eq!(
        battlenet::games(&fixture("battlenet/uninstall.reg")),
        [
            game(
                Launcher::BattleNet,
                "fenris",
                "Diablo IV",
                r"C:\Program Files (x86)\Diablo IV"
            ),
            game(
                Launcher::BattleNet,
                "wow",
                "World of Warcraft",
                r"C:\Program Files (x86)\World of Warcraft"
            ),
        ]
    );
}

#[test]
fn ea_app_games_and_not_those_of_steam() {
    assert_eq!(
        ea::games(&fixture("ea/uninstall.reg")),
        [game(
            Launcher::Ea,
            "{6A0C1D2E-0000-4C3B-9A8E-1F2E3D4C5B6A}",
            "Course Lointaine",
            r"C:\Program Files\EA Games\Course Lointaine"
        )]
    );
}

#[test]
fn ubisoft_games_named_by_their_uninstall_entry_or_their_folder() {
    assert_eq!(
        ubisoft::games(&fixture("ubisoft/installs.reg")),
        [
            game(
                Launcher::Ubisoft,
                "4311",
                "Les Rives d'Argent",
                "C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Les Rives d'Argent"
            ),
            game(
                Launcher::Ubisoft,
                "5595",
                "Cap Horizon",
                "D:/Ubisoft/Cap Horizon"
            ),
        ]
    );
}

#[test]
fn a_game_seen_in_two_views_of_the_registry_counts_once() {
    let registry = RegFile::parse(
        r#"Windows Registry Editor Version 5.00

[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\wow]
"DisplayName"="World of Warcraft"
"InstallLocation"="C:\\Games\\World of Warcraft"
"UninstallString"="\"C:\\ProgramData\\Battle.net\\Agent\\Blizzard Uninstaller.exe\" --uid=wow"

[HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Uninstall\WOW]
"DisplayName"="World of Warcraft (copie)"
"InstallLocation"="D:\\Ailleurs"
"UninstallString"="\"C:\\ProgramData\\Battle.net\\Agent\\Blizzard Uninstaller.exe\" --uid=wow"
"#,
    );
    assert_eq!(
        battlenet::games(&registry),
        [game(
            Launcher::BattleNet,
            "wow",
            "World of Warcraft",
            r"C:\Games\World of Warcraft"
        )]
    );
}

#[test]
fn steam_installed_where_the_registry_says() {
    let registry = RegFile::parse(
        r#"[HKEY_CURRENT_USER\Software\Valve\Steam]
"SteamPath"="d:/jeux/steam/"
"#,
    );
    assert_eq!(
        steam::registered_root(&registry),
        Some(PathBuf::from("d:/jeux/steam"))
    );
    assert_eq!(steam::registered_root(&RegFile::default()), None);
}

#[test]
fn a_launcher_without_games_is_not_installed() {
    use tdj_launchers::{CatalogError, LauncherCatalog};
    // Hors Windows, le registre de la machine est vide.
    if cfg!(not(windows)) {
        let games = gog::CATALOG.installed_games();
        assert!(matches!(games, Err(CatalogError::NotInstalled)));
    }
}

/// Le seul test qui lit le vrai registre : une clé que tout Windows a.
#[cfg(windows)]
#[test]
fn the_machine_registry_reads_keys_and_values() {
    use tdj_launchers::registry::{Registry, SystemRegistry};
    let key = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion";
    assert!(SystemRegistry.string(key, "ProgramFilesDir").is_some());
    assert!(
        SystemRegistry
            .subkeys(key)
            .iter()
            .any(|k| k.eq_ignore_ascii_case("Uninstall"))
    );
}

#[test]
fn gog_galaxy_time_of_gog_games_only() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("galaxy-2.0.db");
    let sql = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gog/galaxy.sql"),
    )
    .unwrap();
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(&sql)
        .unwrap();
    assert_eq!(
        gog::galaxy_playtime(&db).unwrap(),
        [tdj_core::launcher::PriorPlaytime {
            launcher: Launcher::Gog,
            external_id: "1207664663".into(),
            total: std::time::Duration::from_secs(130 * 60),
        }]
    );
}

#[test]
fn an_unreadable_gog_galaxy_base_is_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("galaxy-2.0.db");
    std::fs::write(&db, "pas une base").unwrap();
    assert!(gog::galaxy_playtime(&db).is_err());
}
