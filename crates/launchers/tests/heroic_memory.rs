//! Garde-fou de docs/perf/catalogues.md : relire les jeux installés de
//! Heroic ne construit pas toute sa bibliothèque en mémoire. Seul dans son
//! programme, pour que l'allocateur qui compte ne mesure que lui.

use tdj_launchers::LauncherCatalog;
use tdj_launchers::heroic::Heroic;
use tdj_launchers::testing::CountingAllocator;

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[test]
fn the_library_is_read_without_keeping_its_store_pages() {
    let root = tempfile::tempdir().unwrap();
    for dir in ["gog_store", "store_cache"] {
        std::fs::create_dir_all(root.path().join(dir)).unwrap();
    }
    std::fs::write(
        root.path().join("gog_store/installed.json"),
        r#"{"installed": [{"appName": "1", "install_path": "/jeux/un"}]}"#,
    )
    .unwrap();
    // 500 jeux possédés, chacun avec sa page de boutique, comme les garde
    // Heroic : environ 1 Mio.
    let page = r#"{"about": {"description": "<p>Une page de boutique.</p>"}, "reqs": [{"title": "Système", "minimum": "Windows 10"}], "genres": ["Aventure", "Action"]}"#;
    let games: Vec<String> = (1..=500)
        .map(|n| {
            format!(
                r#"{{"app_name": "{n}", "title": "Jeu {n}", "art_square": "https://images.example/{n}.jpg", "extra": [{}]}}"#,
                [page; 12].join(",")
            )
        })
        .collect();
    let library = format!(r#"{{"games": [{}]}}"#, games.join(","));
    std::fs::write(root.path().join("store_cache/gog_library.json"), &library).unwrap();

    let heroic = Heroic::new(vec![root.path().to_owned()]);
    let (games, peak) = CountingAllocator::peak_during(|| heroic.installed_games().unwrap());
    assert_eq!(games[0].name, "Jeu 1");
    // Le fichier lu d'un bloc, et presque rien d'autre ; construite en
    // entier, la bibliothèque en prenait quinze fois la taille.
    assert!(
        peak < library.len() * 3 / 2,
        "{peak} octets alloués pour une bibliothèque de {}",
        library.len()
    );
}
