//! Catalogue Heroic (T029) sur `tests/fixtures/heroic/` (T028).

use std::path::PathBuf;
use std::time::Duration;

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;
use tdj_launchers::heroic::Heroic;
use tdj_launchers::{CatalogError, LauncherCatalog};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/heroic")
}

fn game(id: &str, name: &str, dir: &str, executable: Option<PathBuf>) -> InstalledGame {
    InstalledGame {
        launcher: Launcher::Heroic,
        external_id: id.to_owned(),
        name: name.to_owned(),
        install_dirs: vec![PathBuf::from(dir)],
        executables: executable.into_iter().collect(),
    }
}

#[test]
fn epic_gog_and_sideloaded_games_without_extras() {
    let games = Heroic::new(vec![fixtures()]).installed_games().unwrap();
    assert_eq!(
        games,
        [
            game(
                "Marelle",
                "Marelle des Cimes",
                "/home/joueur/Games/Heroic/Marelle",
                Some(
                    PathBuf::from("/home/joueur/Games/Heroic/Marelle")
                        .join("Marelle/Binaries/Win64/Marelle.exe")
                ),
            ),
            game(
                "1453375253",
                "Lanterne Rouge",
                "/home/joueur/Games/Heroic/Lanterne Rouge",
                None,
            ),
            game(
                "1207666000",
                "Archipel",
                "/home/joueur/Games/Heroic/Archipel",
                None,
            ),
            // Ajouté à la main : son exécutable seulement.
            InstalledGame {
                install_dirs: Vec::new(),
                ..game(
                    "xk2Pq9ZtR1",
                    "Petit Jeu Maison",
                    "",
                    Some(PathBuf::from("/home/joueur/Jeux/petit-jeu/petit-jeu.sh")),
                )
            },
        ]
    );
}

/// Ni le temps d'un jeu Amazon, que le catalogue ne lit pas, ni un temps
/// nul.
#[test]
fn playtime_in_minutes_of_listed_games() {
    let times = Heroic::new(vec![fixtures()]).prior_playtime().unwrap();
    assert_eq!(
        times,
        [PriorPlaytime {
            launcher: Launcher::Heroic,
            external_id: "Marelle".to_owned(),
            total: Duration::from_secs(754 * 60),
        }]
    );
}

#[test]
fn a_game_seen_in_two_folders_counts_once() {
    let heroic = Heroic::new(vec![fixtures(), fixtures()]);
    assert_eq!(heroic.installed_games().unwrap().len(), 4);
    assert_eq!(heroic.prior_playtime().unwrap().len(), 1);
}

#[test]
fn empty_or_damaged_files_list_no_game() {
    let dir = tempfile::tempdir().unwrap();
    let legendary = dir.path().join("legendaryConfig/legendary");
    std::fs::create_dir_all(&legendary).unwrap();
    std::fs::write(legendary.join("installed.json"), "null").unwrap();
    std::fs::create_dir_all(dir.path().join("gog_store")).unwrap();
    std::fs::write(dir.path().join("gog_store/installed.json"), "{ abîmé").unwrap();
    // Un autre dossier lisible n'en est pas caché.
    let games = Heroic::new(vec![dir.path().to_owned(), fixtures()])
        .installed_games()
        .unwrap();
    assert_eq!(games.len(), 4);
    let alone = Heroic::new(vec![dir.path().to_owned()]).installed_games();
    assert!(matches!(alone, Err(CatalogError::NotInstalled)));
}

#[test]
fn without_its_folder_heroic_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let heroic = Heroic::new(vec![dir.path().join("heroic")]);
    assert!(matches!(
        heroic.installed_games(),
        Err(CatalogError::NotInstalled)
    ));
}
