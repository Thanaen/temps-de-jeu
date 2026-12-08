//! Catalogue Steam (T025) sur les fichiers de `tests/fixtures/steam/` (T024).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tdj_core::classify::{Candidate, Lists, Verdict, classify};
use tdj_core::model::{Launcher, SourceKind};
use tdj_core::testing::process;
use tdj_launchers::steam::{
    Steam, app_id_from_cmdline, app_id_from_env, parse_library_folders, parse_manifest,
};
use tdj_launchers::{CatalogError, LauncherCatalog};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/steam")
}

fn fixture(name: &str) -> String {
    let path = fixtures().join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn copy_manifest(id: u32, library: &Path) {
    let steamapps = library.join("steamapps");
    fs::create_dir_all(&steamapps).unwrap();
    let name = format!("appmanifest_{id}.acf");
    fs::copy(fixtures().join(&name), steamapps.join(&name)).unwrap();
}

/// Une installation de Steam dans un dossier temporaire : la racine porte
/// Hades et les outils, une seconde bibliothèque porte Elden Ring et
/// Factorio en cours de téléchargement, une troisième n'existe plus.
fn steam_tree() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Steam");
    let library = dir.path().join("SteamLibrary");
    for id in [228_980, 1_493_710, 1_628_350, 1_145_360] {
        copy_manifest(id, &root);
    }
    for id in [1_245_620, 427_520] {
        copy_manifest(id, &library);
    }
    let gone = dir.path().join("Débranché");
    let folders = format!(
        "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"2\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
        escape(&root),
        escape(&library),
        escape(&gone),
    );
    fs::write(root.join("steamapps/libraryfolders.vdf"), folders).unwrap();
    (dir, root, library)
}

fn escape(path: &Path) -> String {
    path.display().to_string().replace('\\', "\\\\")
}

#[test]
fn library_folders_in_both_formats() {
    assert_eq!(
        parse_library_folders(&fixture("windows/libraryfolders.vdf")).unwrap(),
        [
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"D:\SteamLibrary")
        ]
    );
    assert_eq!(
        parse_library_folders(&fixture("linux/libraryfolders.vdf")).unwrap(),
        [
            PathBuf::from("/home/player/.local/share/Steam"),
            PathBuf::from("/mnt/games/SteamLibrary")
        ]
    );
    assert_eq!(
        parse_library_folders(&fixture("legacy-libraryfolders.vdf")).unwrap(),
        [
            PathBuf::from(r"D:\SteamLibrary"),
            PathBuf::from(r"E:\Jeux\Steam")
        ]
    );
}

#[test]
fn manifests_keep_installed_games_only() {
    let hades = parse_manifest(&fixture("appmanifest_1145360.acf"))
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            hades.app_id,
            hades.name.as_str(),
            hades.install_dir.as_str()
        ),
        (1_145_360, "Hades", "Hades")
    );
    assert_eq!(
        parse_manifest(&fixture("appmanifest_1245620.acf"))
            .unwrap()
            .unwrap()
            .name,
        "ELDEN RING"
    );
    // Outils de Steam et téléchargement en cours : pas des jeux installés.
    for tool in [1_493_710, 1_628_350, 228_980, 427_520] {
        let text = fixture(&format!("appmanifest_{tool}.acf"));
        assert_eq!(parse_manifest(&text).unwrap(), None, "{tool}");
    }
    assert!(parse_manifest("\"AppState\"\n{\n\t\"name\"\t\"x\"\n}\n").is_err());
}

#[test]
fn installed_games_across_libraries() {
    let (_dir, root, library) = steam_tree();
    let steam = Steam::new(vec![root.clone(), root.join("absent")]);
    assert_eq!(steam.launcher(), Launcher::Steam);
    let games = steam.installed_games().unwrap();
    let found: Vec<(&str, &str, &Path)> = games
        .iter()
        .map(|g| {
            (
                g.external_id.as_str(),
                g.name.as_str(),
                g.install_dirs[0].as_path(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "1145360",
                "Hades",
                root.join("steamapps/common/Hades").as_path()
            ),
            (
                "1245620",
                "ELDEN RING",
                library.join("steamapps/common/ELDEN RING").as_path()
            ),
        ]
    );
}

#[test]
fn the_same_root_twice_lists_each_game_once() {
    let (_dir, root, _) = steam_tree();
    let steam = Steam::new(vec![root.clone(), root.join("../Steam")]);
    assert_eq!(steam.installed_games().unwrap().len(), 2);
}

#[test]
fn absent_steam_is_not_an_error_to_report() {
    let dir = tempfile::tempdir().unwrap();
    let steam = Steam::new(vec![dir.path().join("Steam")]);
    assert!(matches!(
        steam.installed_games(),
        Err(CatalogError::NotInstalled)
    ));
    assert!(matches!(
        steam.prior_playtime(),
        Err(CatalogError::NotInstalled)
    ));
}

#[test]
fn prior_playtime_of_the_most_recent_account() {
    let (_dir, root, _) = steam_tree();
    fs::create_dir_all(root.join("config")).unwrap();
    fs::write(
        root.join("config/loginusers.vdf"),
        fixture("loginusers.vdf"),
    )
    .unwrap();
    // 76561198000000001 − 76561197960265728 : le dossier du compte.
    let config = root.join("userdata/39734273/config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("localconfig.vdf"), fixture("localconfig.vdf")).unwrap();
    // Le compte secondaire n'est pas lu.
    let other = root.join("userdata/39734274/config");
    fs::create_dir_all(&other).unwrap();
    fs::write(
        other.join("localconfig.vdf"),
        "\"UserLocalConfigStore\"\n{\n}\n",
    )
    .unwrap();

    let mut times = Steam::new(vec![root]).prior_playtime().unwrap();
    times.sort_by(|a, b| a.external_id.cmp(&b.external_id));
    let found: Vec<(&str, Duration)> = times
        .iter()
        .map(|t| (t.external_id.as_str(), t.total))
        .collect();
    // Proton (outil, temps nul) et une appli sans Playtime n'y sont pas.
    assert_eq!(
        found,
        [
            ("1145360", Duration::from_secs(5826 * 60)),
            ("1245620", Duration::from_secs(9314 * 60)),
        ]
    );
}

#[test]
fn app_id_of_a_process_launched_by_steam() {
    let cmdline: Vec<String> = fixture("reaper-cmdline.txt")
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(app_id_from_cmdline(&cmdline), Some(1_245_620));
    assert_eq!(app_id_from_cmdline(&["reaper", "AppId=1"]), None);
    assert_eq!(
        app_id_from_cmdline(&["reaper", "SteamLaunch", "--", "AppId=1"]),
        None
    );
    assert_eq!(app_id_from_env(Some("1145360")), Some(1_145_360));
    assert_eq!(app_id_from_env(Some("0")), None);
    assert_eq!(app_id_from_env(Some("x")), None);
    assert_eq!(app_id_from_env(None), None);
}

/// Du catalogue au classement : l'exécutable d'un jeu de la bibliothèque est
/// reconnu sous le nom que Steam lui donne.
#[test]
fn catalog_feeds_the_classifier() {
    let (_dir, _root, library) = steam_tree();
    let steam = Steam::new(vec![_root]);
    let games = steam.installed_games().unwrap();
    let exe = library.join("steamapps/common/ELDEN RING/Game/eldenring.exe");
    let mut info = process(1, exe.to_str().unwrap());
    info.runs_under_wine = true;
    let candidate = Candidate {
        process: &info,
        correction: None,
        siblings: &[],
        fullscreen_for: Duration::ZERO,
    };
    match classify(&candidate, &games, Lists::embedded()) {
        Verdict::Game(title) => {
            assert_eq!(title.name, "ELDEN RING");
            assert_eq!(title.source, SourceKind::Launcher(Launcher::Steam));
            assert_eq!(title.external_id, "1245620");
        }
        other => panic!("{other:?}"),
    }
}
