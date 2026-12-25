//! Catalogue Lutris (T029) sur `tests/fixtures/lutris/` (T028).

use std::path::PathBuf;
use std::time::Duration;

use tdj_core::classify::{Candidate, Lists, Verdict, classify};
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::{Launcher, SourceKind};
use tdj_core::testing::process;
use tdj_launchers::lutris::{Install, Lutris};
use tdj_launchers::{CatalogError, LauncherCatalog};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/lutris")
}

/// Une installation dont la `pga.db` est faite à partir du fixture, dans un
/// dossier temporaire.
fn install(dir: &tempfile::TempDir) -> Install {
    let database = dir.path().join("pga.db");
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute_batch(&std::fs::read_to_string(fixtures().join("pga.sql")).unwrap())
        .unwrap();
    Install {
        database,
        game_configs: vec![dir.path().join("absent"), fixtures().join("games")],
    }
}

/// `rel` sous `dir`, joint comme le fait le catalogue (séparateur de l'OS).
fn under(dir: &str, rel: &str) -> PathBuf {
    PathBuf::from(dir).join(rel)
}

fn game(id: &str, name: &str, dir: Option<&str>, exe: PathBuf) -> InstalledGame {
    InstalledGame {
        launcher: Launcher::Lutris,
        external_id: id.to_owned(),
        name: name.to_owned(),
        install_dirs: dir.map(PathBuf::from).into_iter().collect(),
        executables: vec![exe],
    }
}

#[test]
fn installed_games_with_their_configured_executable() {
    let dir = tempfile::tempdir().unwrap();
    let games = Lutris::new(vec![install(&dir)]).installed_games().unwrap();
    assert_eq!(
        games,
        [
            game(
                "forge-lointaine",
                "Forge Lointaine",
                Some("/home/joueur/Games/forge-lointaine"),
                under("/home/joueur/Games/forge-lointaine", "forge.x86_64")
            ),
            // Un jeu Wine : son exécutable, pas son préfixe.
            game(
                "brumes-de-givre",
                "Brumes de Givre",
                None,
                under(
                    "/home/joueur/Games/brumes-de-givre",
                    "drive_c/Program Files/Brumes/brumes.exe"
                )
            ),
            game(
                "carte-mystere",
                "Carte Mystère",
                None,
                PathBuf::from("/opt/carte-mystere/carte")
            ),
            // Le launcher et le jeu importé de lui déclarent le même
            // exécutable : ni l'un ni l'autre ne le garde. Un dossier partagé
            // n'est à aucun des deux jeux natifs.
            game(
                "duo-nord",
                "Duo Nord",
                None,
                under("/home/joueur/Games/duo", "nord/nord.sh")
            ),
            game(
                "duo-sud",
                "Duo Sud",
                None,
                under("/home/joueur/Games/duo", "sud/sud.sh")
            ),
            // Ligne repliée et caractères échappés par PyYAML.
            game(
                "ville-engloutie",
                "La Ville Engloutie de l'Été",
                None,
                under(
                    "/home/joueur/Games/portail-bleu",
                    "drive_c/Program Files (x86)/Portail Bleu/jeux/La Ville Engloutie de l'Été/bin/ville.exe"
                )
            ),
        ]
    );
}

fn verdict(games: &[InstalledGame], exe: &str) -> Verdict {
    let mut info = process(1, exe);
    info.runs_under_wine = true;
    let candidate = Candidate {
        process: &info,
        correction: None,
        siblings: &[],
        fullscreen_for: Duration::ZERO,
    };
    classify(&candidate, games, Lists::embedded())
}

#[test]
fn a_launcher_does_not_name_the_games_under_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let games = Lutris::new(vec![install(&dir)]).installed_games().unwrap();
    let jeux = "/home/joueur/Games/portail-bleu/drive_c/Program Files (x86)/Portail Bleu/jeux";
    match verdict(
        &games,
        &format!("{jeux}/La Ville Engloutie de l'Été/bin/ville.exe"),
    ) {
        Verdict::Game(title) => {
            assert_eq!(title.name, "La Ville Engloutie de l'Été");
            assert_eq!(title.source, SourceKind::Launcher(Launcher::Lutris));
        }
        other => panic!("{other:?}"),
    }
    let other = verdict(&games, &format!("{jeux}/Tour de Garde/TourDeGarde.exe"));
    assert!(!matches!(other, Verdict::Game(_)), "{other:?}");
}

#[test]
fn playtime_in_hours_of_installed_games() {
    let dir = tempfile::tempdir().unwrap();
    let times = Lutris::new(vec![install(&dir)]).prior_playtime().unwrap();
    let time = |id: &str, secs| PriorPlaytime {
        launcher: Launcher::Lutris,
        external_id: id.to_owned(),
        total: Duration::from_secs(secs),
    };
    assert_eq!(
        times,
        [
            time("forge-lointaine", 45_000),
            time("brumes-de-givre", 900),
            time("portail-bleu", 3_600),
        ]
    );
}

#[test]
fn the_first_installation_wins() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut flatpak = install(&second);
    flatpak.game_configs = Vec::new();
    let games = Lutris::new(vec![install(&first), flatpak])
        .installed_games()
        .unwrap();
    assert_eq!(games.len(), 6);
    assert_eq!(
        games[0].executables,
        [under("/home/joueur/Games/forge-lointaine", "forge.x86_64")]
    );
}

/// Une installation illisible à côté d'une autre : les jeux de l'autre se
/// reconnaissent, mais le temps attend que les deux se lisent.
#[test]
fn an_unreadable_installation_holds_the_playtime_not_the_games() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let readable = install(&first);
    let damaged = Install {
        database: second.path().join("pga.db"),
        game_configs: Vec::new(),
    };
    std::fs::write(&damaged.database, "pas une base SQLite").unwrap();
    for installs in [
        vec![readable.clone(), damaged.clone()],
        vec![damaged.clone(), readable.clone()],
    ] {
        let lutris = Lutris::new(installs);
        assert_eq!(lutris.installed_games().unwrap().len(), 6);
        assert!(matches!(
            lutris.prior_playtime(),
            Err(CatalogError::Format { .. })
        ));
    }

    // Le seul jeu lisible n'a ni exécutable ni dossier à déclarer : Lutris
    // n'en est pas absent pour autant.
    let bare = tempfile::tempdir().unwrap();
    let mut wine_only = install(&bare);
    wine_only.game_configs = Vec::new();
    rusqlite::Connection::open(&wine_only.database)
        .unwrap()
        .execute("DELETE FROM games WHERE runner != 'wine'", [])
        .unwrap();
    assert!(matches!(
        Lutris::new(vec![wine_only, damaged.clone()]).installed_games(),
        Err(CatalogError::Format { .. })
    ));

    std::fs::remove_file(&damaged.database).unwrap();
    let lutris = Lutris::new(vec![readable, install(&second)]);
    assert_eq!(lutris.prior_playtime().unwrap().len(), 3);
}

#[test]
fn without_its_database_lutris_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let lutris = Lutris::new(vec![Install {
        database: dir.path().join("pga.db"),
        game_configs: Vec::new(),
    }]);
    assert!(matches!(
        lutris.installed_games(),
        Err(CatalogError::NotInstalled)
    ));
}

#[test]
fn a_damaged_database_is_a_format_error() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("pga.db");
    std::fs::write(&database, "pas une base SQLite").unwrap();
    let lutris = Lutris::new(vec![Install {
        database,
        game_configs: Vec::new(),
    }]);
    assert!(matches!(
        lutris.installed_games(),
        Err(CatalogError::Format { .. })
    ));
}

#[test]
fn the_cover_is_the_one_lutris_downloaded_beside_its_database() {
    let dir = tempfile::tempdir().unwrap();
    let coverart = dir.path().join("coverart");
    std::fs::create_dir_all(&coverart).unwrap();
    std::fs::write(coverart.join("astrolabe.jpg"), b"image").unwrap();
    std::fs::write(coverart.join("brume.png"), b"image").unwrap();
    let lutris = Lutris::new(vec![
        Install {
            database: dir.path().join("absent/pga.db"),
            game_configs: Vec::new(),
        },
        Install {
            database: dir.path().join("pga.db"),
            game_configs: Vec::new(),
        },
    ]);
    assert_eq!(
        lutris.cover("astrolabe"),
        Some(coverart.join("astrolabe.jpg"))
    );
    assert_eq!(lutris.cover("brume"), Some(coverart.join("brume.png")));
    assert_eq!(lutris.cover("sans-jaquette"), None);
    // Un identifiant qui sortirait du dossier n'est pas suivi.
    std::fs::write(dir.path().join("pga.jpg"), b"image").unwrap();
    assert_eq!(lutris.cover("../pga"), None);
}
