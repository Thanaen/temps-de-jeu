//! Panel de SC-001 et corpus de SC-002 (`tests/panel/`), lus par les tests
//! du panel et du classement.

#![allow(dead_code)]

use std::path::PathBuf;

use serde::Deserialize;
use tdj_core::model::Launcher;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Os {
    Windows,
    Macos,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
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
pub enum Category {
    Browser,
    Development,
    Office,
    Video,
    Launcher,
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub os: Os,
    pub source: Source,
    pub steam_app_id: Option<u32>,
    pub executables: Vec<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub name: String,
    pub os: Os,
    pub category: Category,
    pub executables: Vec<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    pub game: Vec<Game>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Corpus {
    pub program: Vec<Program>,
}

fn read(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/panel")
        .join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn games() -> Vec<Game> {
    toml::from_str::<Panel>(&read("games.toml"))
        .expect("games.toml")
        .game
}

pub fn programs() -> Vec<Program> {
    toml::from_str::<Corpus>(&read("non-games.toml"))
        .expect("non-games.toml")
        .program
}

impl Source {
    /// Launcher qui déclare les jeux de cette source, s'il y en a un.
    pub fn launcher(self) -> Option<Launcher> {
        match self {
            Source::Steam | Source::Proton => Some(Launcher::Steam),
            Source::Epic => Some(Launcher::Epic),
            Source::Gog => Some(Launcher::Gog),
            Source::BattleNet => Some(Launcher::BattleNet),
            Source::Ea => Some(Launcher::Ea),
            Source::Ubisoft => Some(Launcher::Ubisoft),
            Source::Lutris => Some(Launcher::Lutris),
            Source::Heroic => Some(Launcher::Heroic),
            Source::AppStore => Some(Launcher::MacAppStore),
            Source::Wine | Source::Direct | Source::Emulator => None,
        }
    }
}
