//! Vérifie que le panel de SC-001 et le corpus de SC-002 (`tests/panel/`)
//! se chargent et couvrent ce que la spec exige. Les tests de détection
//! (T020, T075) liront les mêmes fichiers avec les mêmes types.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Os {
    Windows,
    Macos,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Source {
    Steam,
    Proton,
    Epic,
    Gog,
    BattleNet,
    Ea,
    Ubisoft,
    Lutris,
    Heroic,
    AppStore,
    Wine,
    Direct,
    Emulator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Category {
    Browser,
    Development,
    Office,
    Video,
    Launcher,
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Game {
    id: String,
    name: String,
    os: Os,
    source: Source,
    steam_app_id: Option<u32>,
    executables: Vec<String>,
    #[allow(dead_code)]
    note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Program {
    name: String,
    os: Os,
    category: Category,
    executables: Vec<String>,
    #[allow(dead_code)]
    note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    game: Vec<Game>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Corpus {
    program: Vec<Program>,
}

fn read(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/panel")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn games() -> Vec<Game> {
    toml::from_str::<Panel>(&read("games.toml"))
        .expect("games.toml")
        .game
}

fn programs() -> Vec<Program> {
    toml::from_str::<Corpus>(&read("non-games.toml"))
        .expect("non-games.toml")
        .program
}

fn os_name(os: Os) -> &'static str {
    match os {
        Os::Windows => "windows",
        Os::Macos => "macos",
        Os::Linux => "linux",
    }
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::Steam => "steam",
        Source::Proton => "proton",
        Source::Epic => "epic",
        Source::Gog => "gog",
        Source::BattleNet => "battle-net",
        Source::Ea => "ea",
        Source::Ubisoft => "ubisoft",
        Source::Lutris => "lutris",
        Source::Heroic => "heroic",
        Source::AppStore => "app-store",
        Source::Wine => "wine",
        Source::Direct => "direct",
        Source::Emulator => "emulator",
    }
}

/// Le dernier composant d'un exécutable a la forme attendue pour son OS.
fn executable_fits(os: Os, executable: &str) -> bool {
    !executable.is_empty()
        && !executable.contains(['/', '\\'])
        && match os {
            Os::Macos => executable.ends_with(".app") || !executable.contains('.'),
            Os::Windows => {
                let lower = executable.to_ascii_lowercase();
                lower.ends_with(".exe") || lower.ends_with(".bin")
            }
            Os::Linux => true,
        }
}

#[test]
fn panel_has_fifty_well_formed_games() {
    let games = games();
    assert_eq!(games.len(), 50, "SC-001 fixe le panel à 50 jeux");

    let mut ids = HashSet::new();
    for game in &games {
        assert!(ids.insert(game.id.as_str()), "id en double : {}", game.id);
        let prefix = format!("{}-{}-", os_name(game.os), source_name(game.source));
        assert!(
            game.id.starts_with(&prefix),
            "{} doit commencer par {prefix}",
            game.id
        );
        assert!(!game.name.trim().is_empty(), "{} : nom vide", game.id);
        assert!(
            !game.executables.is_empty(),
            "{} : aucun exécutable",
            game.id
        );
        for executable in &game.executables {
            assert!(
                executable_fits(game.os, executable),
                "{} : exécutable {executable:?}",
                game.id
            );
        }
        let from_steam = matches!(game.source, Source::Steam | Source::Proton);
        assert_eq!(
            game.steam_app_id.is_some(),
            from_steam,
            "{} : steam_app_id seulement et toujours pour Steam et Proton",
            game.id
        );
    }
}

#[test]
fn panel_covers_every_launcher_of_fr_002() {
    let pairs: BTreeSet<(Os, Source)> = games().iter().map(|g| (g.os, g.source)).collect();
    let required = [
        (Os::Windows, Source::Steam),
        (Os::Windows, Source::Epic),
        (Os::Windows, Source::Gog),
        (Os::Windows, Source::BattleNet),
        (Os::Windows, Source::Ea),
        (Os::Windows, Source::Ubisoft),
        (Os::Windows, Source::Direct),
        (Os::Linux, Source::Steam),
        (Os::Linux, Source::Proton),
        (Os::Linux, Source::Lutris),
        (Os::Linux, Source::Heroic),
        (Os::Linux, Source::Wine),
        (Os::Macos, Source::Steam),
        (Os::Macos, Source::AppStore),
    ];
    for pair in required {
        assert!(pairs.contains(&pair), "aucun jeu pour {pair:?}");
    }
    for os in [Os::Windows, Os::Macos, Os::Linux] {
        assert!(
            pairs.contains(&(os, Source::Emulator)),
            "aucun émulateur sur {os:?} (FR-057)"
        );
    }
}

#[test]
fn corpus_covers_every_category_of_fr_004_on_each_os() {
    let programs = programs();
    let pairs: BTreeSet<(Os, Category)> = programs.iter().map(|p| (p.os, p.category)).collect();
    for os in [Os::Windows, Os::Macos, Os::Linux] {
        for category in [
            Category::Browser,
            Category::Development,
            Category::Office,
            Category::Video,
            Category::Launcher,
        ] {
            assert!(
                pairs.contains(&(os, category)),
                "aucun programme {category:?} sur {os:?}"
            );
        }
    }
    for program in &programs {
        assert!(
            !program.executables.is_empty(),
            "{} : aucun exécutable",
            program.name
        );
        for executable in &program.executables {
            let fits = executable_fits(program.os, executable)
                // Sous Linux, Wine fait tourner des exécutables Windows.
                || (program.os == Os::Linux && executable.ends_with(".exe"));
            assert!(fits, "{} : exécutable {executable:?}", program.name);
        }
    }
}

#[test]
fn no_executable_is_both_a_game_and_a_non_game() {
    let games: HashSet<(Os, String)> = games()
        .into_iter()
        .flat_map(|g| {
            g.executables
                .into_iter()
                .map(move |e| (g.os, e.to_lowercase()))
        })
        .collect();
    for program in programs() {
        for executable in &program.executables {
            assert!(
                !games.contains(&(program.os, executable.to_lowercase())),
                "{executable} est à la fois un jeu et un non-jeu sur {:?}",
                program.os
            );
        }
    }
}
