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

/// Un dossier de Heroic avec des bibliothèques et un cache d'images.
fn with_images(libraries: &[(&str, &str)], cached: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (file, json) in libraries {
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, json).unwrap();
    }
    let cache = root.path().join("images-cache");
    std::fs::create_dir_all(&cache).unwrap();
    for digest in cached {
        std::fs::write(cache.join(digest), b"image").unwrap();
    }
    root
}

#[test]
fn the_cover_is_the_grid_image_heroic_already_cached() {
    // Empreintes SHA-256 des adresses que demande la grille de Heroic :
    // celle d'un jeu Epic porte les paramètres de redimensionnement.
    let marelle = "3ff6364e8ac2ac44d927ea4e0fe9da028eb097f02b054ea99841f6e2a82daf68";
    let archipel = "e151aedd9ebe71408cdc853bd67859409278f0b9bd5320f605fc6a829525de74";
    let root = with_images(
        &[
            (
                "store_cache/legendary_library.json",
                r#"{"library": [{"app_name": "Marelle",
                    "art_square": "https://cdn1.epicgames.com/marelle-tall.jpg"}]}"#,
            ),
            (
                "store_cache/gog_library.json",
                r#"{"games": [
                    {"app_name": "1207666000",
                     "art_square": "https://images.gog-statics.com/archipel.jpg"},
                    {"app_name": "1453375253",
                     "art_square": "https://images.gog-statics.com/lanterne.jpg"}]}"#,
            ),
        ],
        &[marelle, archipel],
    );
    let heroic = Heroic::new(vec![root.path().join("absent"), root.path().to_owned()]);
    let cache = root.path().join("images-cache");
    assert_eq!(heroic.cover("Marelle"), Some(cache.join(marelle)));
    assert_eq!(heroic.cover("1207666000"), Some(cache.join(archipel)));
    // Pas encore téléchargée par Heroic, ou jeu inconnu : rien.
    assert_eq!(heroic.cover("1453375253"), None);
    assert_eq!(heroic.cover("Inconnu"), None);
}

#[test]
fn a_strange_library_entry_does_not_hide_the_others() {
    // Des jeux GOG installés, nommés par la bibliothèque : une entrée qui
    // n'est pas un objet, ou dont le nom n'est pas un texte, est sautée.
    let root = with_images(
        &[
            (
                "gog_store/installed.json",
                r#"{"installed": [
                    {"appName": "1", "install_path": "/jeux/un"},
                    {"appName": "2", "install_path": "/jeux/deux"},
                    {"appName": "3", "install_path": "/jeux/trois"}]}"#,
            ),
            (
                "store_cache/gog_library.json",
                r#"{"autre": {"games": []}, "games": [
                    5, "texte", null, [1, {"app_name": "1"}],
                    {"app_name": "1", "title": 7, "extra": {"about": {"title": "Pas lui"}}},
                    {"app_name": "2", "title": "Deuxième", "art_square": null},
                    {"title": "Sans identifiant"},
                    {"app_name": "3", "title": "Troisième", "extra": [{"title": "Pas lui"}]}]}"#,
            ),
        ],
        &[],
    );
    let names: Vec<String> = Heroic::new(vec![root.path().to_owned()])
        .installed_games()
        .unwrap()
        .into_iter()
        .map(|game| game.name)
        .collect();
    assert_eq!(names, ["un", "Deuxième", "Troisième"]);

    // Une bibliothèque abîmée ne donne aucun nom : le dossier le remplace.
    std::fs::write(
        root.path().join("store_cache/gog_library.json"),
        r#"{"games": [{"app_name": "2", "title": "Deuxième"}"#,
    )
    .unwrap();
    let names: Vec<String> = Heroic::new(vec![root.path().to_owned()])
        .installed_games()
        .unwrap()
        .into_iter()
        .map(|game| game.name)
        .collect();
    assert_eq!(names, ["un", "deux", "trois"]);
}

#[test]
fn a_library_may_list_its_games_by_name() {
    let marelle = "3ff6364e8ac2ac44d927ea4e0fe9da028eb097f02b054ea99841f6e2a82daf68";
    let root = with_images(
        &[(
            "store_cache/legendary_library.json",
            r#"{"library": {"Marelle": {"app_name": "Marelle",
                "art_square": "https://cdn1.epicgames.com/marelle-tall.jpg"}, "Autre": 3}}"#,
        )],
        &[marelle],
    );
    let heroic = Heroic::new(vec![root.path().to_owned()]);
    assert_eq!(
        heroic.cover("Marelle"),
        Some(root.path().join("images-cache").join(marelle))
    );
}

#[test]
fn a_broken_store_page_does_not_hide_the_names() {
    // Une description coupée au milieu d'un emoji : `JSON.stringify` écrit
    // la moitié qui reste telle quelle, ce que `serde_json` refuse de lire
    // comme texte. Elle n'est que survolée.
    let root = with_images(
        &[
            (
                "gog_store/installed.json",
                r#"{"installed": [{"appName": "1", "install_path": "/jeux/un"}]}"#,
            ),
            (
                "store_cache/gog_library.json",
                r#"{"games": [{"app_name": "1", "title": "Premier",
                    "extra": {"about": {"description": "Un monde \ud83c"}}}]}"#,
            ),
        ],
        &[],
    );
    let games = Heroic::new(vec![root.path().to_owned()])
        .installed_games()
        .unwrap();
    assert_eq!(games[0].name, "Premier");
}
