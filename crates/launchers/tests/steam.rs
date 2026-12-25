//! Catalogue Steam (T025) sur les fichiers de `tests/fixtures/steam/` (T024).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tdj_core::classify::{Candidate, Lists, Verdict, classify};
use tdj_core::model::{Launcher, SourceKind};
use tdj_core::testing::process;
use tdj_launchers::steam::Steam;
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

/// `libraryfolders.vdf` au format actuel, chemins échappés comme Steam le
/// fait.
fn library_folders(paths: &[&Path]) -> String {
    let entries: String = paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let path = path.display().to_string().replace('\\', "\\\\");
            format!("\t\"{i}\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t}}\n")
        })
        .collect();
    format!("\"libraryfolders\"\n{{\n{entries}}}\n")
}

/// Une installation de Steam dans un dossier temporaire : la racine porte
/// Hades et des outils de Steam, une seconde bibliothèque porte Elden Ring
/// et Factorio en cours de téléchargement, une troisième n'existe plus.
struct Tree {
    _dir: tempfile::TempDir,
    root: PathBuf,
    library: PathBuf,
}

impl Tree {
    fn new() -> Tree {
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
        let folders = library_folders(&[&root, &library, &gone]);
        fs::write(root.join("steamapps/libraryfolders.vdf"), folders).unwrap();
        Tree {
            _dir: dir,
            root,
            library,
        }
    }

    fn folders_file(&self) -> PathBuf {
        self.root.join("steamapps/libraryfolders.vdf")
    }

    fn with_account(self) -> Tree {
        fs::create_dir_all(self.root.join("config")).unwrap();
        fs::write(
            self.root.join("config/loginusers.vdf"),
            fixture("loginusers.vdf"),
        )
        .unwrap();
        // 76561198000000001 − 76561197960265728 : le dossier du compte.
        let config = self.root.join("userdata/39734273/config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("localconfig.vdf"), fixture("localconfig.vdf")).unwrap();
        self
    }
}

fn listed(games: &[tdj_core::launcher::InstalledGame]) -> Vec<(&str, &str, &Path)> {
    games
        .iter()
        .map(|g| {
            (
                g.external_id.as_str(),
                g.name.as_str(),
                g.install_dirs[0].as_path(),
            )
        })
        .collect()
}

#[test]
fn installed_games_across_libraries() {
    let tree = Tree::new();
    let steam = Steam::new(vec![tree.root.clone(), tree.root.join("absent")]);
    let games = steam.installed_games().unwrap();
    // Ni les outils de Steam, ni Factorio en cours de téléchargement, ni la
    // bibliothèque débranchée.
    assert_eq!(
        listed(&games),
        [
            (
                "1145360",
                "Hades",
                tree.root.join("steamapps/common/Hades").as_path()
            ),
            (
                "1245620",
                "ELDEN RING",
                tree.library.join("steamapps/common/ELDEN RING").as_path()
            ),
        ]
    );
}

/// Les outils de Proton restent dehors, quelle que soit leur version ; un
/// jeu dont le titre commence par ce mot est un jeu.
#[test]
fn a_game_titled_like_proton_is_not_a_tool() {
    let tools = [
        "Proton 3.16 Beta",
        "Proton 9.0 (Beta)",
        "Proton 11.0 (ARM64)",
        "Proton Experimental",
        "Proton Hotfix",
        "Proton Next",
        "Proton EasyAntiCheat Runtime",
        "Proton BattlEye Runtime",
        "Proton Voice Files",
        "Steam Linux Runtime 4.0",
    ];
    let games = ["Proton Pulse", "Proton & Electron", "Protonwar"];
    let dir = tempfile::tempdir().unwrap();
    let steamapps = dir.path().join("steamapps");
    fs::create_dir_all(&steamapps).unwrap();
    for (id, name) in (9_000_001..).zip(tools.iter().chain(&games)) {
        fs::write(
            steamapps.join(format!("appmanifest_{id}.acf")),
            format!(
                "\"AppState\"\n{{\n\t\"appid\"\t\"{id}\"\n\t\"name\"\t\"{name}\"\n\t\"StateFlags\"\t\"4\"\n\t\"installdir\"\t\"{name}\"\n}}\n"
            ),
        )
        .unwrap();
    }
    let mut found: Vec<String> = Steam::new(vec![dir.path().to_owned()])
        .installed_games()
        .unwrap()
        .into_iter()
        .map(|game| game.name)
        .collect();
    found.sort();
    assert_eq!(found, ["Proton & Electron", "Proton Pulse", "Protonwar"]);
}

#[test]
fn legacy_library_folders_are_read() {
    let tree = Tree::new();
    let legacy = format!(
        "\"LibraryFolders\"\n{{\n\t\"TimeNextStatsReport\"\t\"1700000000\"\n\t\"1\"\t\"{}\"\n}}\n",
        tree.library.display().to_string().replace('\\', "\\\\")
    );
    fs::write(tree.folders_file(), legacy).unwrap();
    let games = Steam::new(vec![tree.root.clone()])
        .installed_games()
        .unwrap();
    assert_eq!(games.len(), 2);
}

#[test]
fn a_damaged_library_file_still_lists_the_root() {
    let tree = Tree::new();
    fs::write(tree.folders_file(), "").unwrap();
    let games = Steam::new(vec![tree.root.clone()])
        .installed_games()
        .unwrap();
    assert_eq!(
        listed(&games)[..],
        [(
            "1145360",
            "Hades",
            tree.root.join("steamapps/common/Hades").as_path()
        )]
    );
}

#[test]
fn the_same_root_twice_lists_each_game_once() {
    let tree = Tree::new();
    let steam = Steam::new(vec![tree.root.clone(), tree.root.join("../Steam")]);
    assert_eq!(steam.installed_games().unwrap().len(), 2);
}

/// `~/.steam/steam` est souvent un lien : les dossiers rendus sont ceux que
/// Steam écrit, réels, comme le chemin d'un processus en cours.
#[cfg(unix)]
#[test]
fn a_linked_root_gives_real_install_dirs() {
    let tree = Tree::new();
    let link = tree.root.with_file_name("lien");
    std::os::unix::fs::symlink(&tree.root, &link).unwrap();
    let games = Steam::new(vec![link]).installed_games().unwrap();
    assert_eq!(
        games[0].install_dirs,
        [tree.root.join("steamapps/common/Hades")]
    );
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
    let tree = Tree::new().with_account();
    // Le compte secondaire n'est pas lu.
    let other = tree.root.join("userdata/39734274/config");
    fs::create_dir_all(&other).unwrap();
    fs::write(
        other.join("localconfig.vdf"),
        "\"UserLocalConfigStore\"\n{\n}\n",
    )
    .unwrap();

    // Une ancienne installation sans compte, vue en premier, ne cache pas
    // celle qui sert.
    let stale = tree.root.with_file_name("Ancien");
    fs::create_dir_all(stale.join("steamapps")).unwrap();

    let mut times = Steam::new(vec![stale, tree.root.clone()])
        .prior_playtime()
        .unwrap();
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

/// Du catalogue au classement : l'exécutable d'un jeu de la bibliothèque est
/// reconnu sous le nom que Steam lui donne.
#[test]
fn catalog_feeds_the_classifier() {
    let tree = Tree::new();
    let games = Steam::new(vec![tree.root.clone()])
        .installed_games()
        .unwrap();
    let exe = tree
        .library
        .join("steamapps/common/ELDEN RING/Game/eldenring.exe");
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

#[test]
fn a_local_config_cut_short_after_the_apps_still_gives_their_times() {
    let tree = Tree::new().with_account();
    // Fichier coupé en pleine écriture, après l'objet des applis.
    let config = tree.root.join("userdata/39734273/config/localconfig.vdf");
    let text = fs::read_to_string(&config).unwrap();
    let end = text.rfind('}').unwrap();
    fs::write(
        &config,
        format!("{}\t\"friends\"\n\t{{\n\t\t\"1\"", &text[..end]),
    )
    .unwrap();

    let mut times = Steam::new(vec![tree.root.clone()])
        .prior_playtime()
        .unwrap();
    times.sort_by(|a, b| a.external_id.cmp(&b.external_id));
    let found: Vec<&str> = times.iter().map(|t| t.external_id.as_str()).collect();
    assert_eq!(found, ["1145360", "1245620"]);
}
