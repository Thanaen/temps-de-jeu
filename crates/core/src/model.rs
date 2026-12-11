//! Vocabulaire partagé par la détection, le stockage et l'interface
//! (data-model.md). Chaque valeur a une forme texte stable : c'est elle que
//! la base enregistre, et celle que porte le protocole entre l'agent et
//! l'interface (contracts/ipc.md).

use serde::{Deserialize, Serialize};

/// Identifiant d'un jeu en base (`game.id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GameId(pub i64);

/// Identifiant d'un programme en base (`program.id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProgramId(pub i64);

/// Identifiant d'une session en base (`session.id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub i64);

/// Launcher qui fournit un catalogue de jeux installés (FR-002, research.md R7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Launcher {
    Steam,
    Epic,
    Gog,
    BattleNet,
    Ea,
    Ubisoft,
    Lutris,
    Heroic,
    MacAppStore,
}

impl Launcher {
    pub const ALL: [Launcher; 9] = [
        Launcher::Steam,
        Launcher::Epic,
        Launcher::Gog,
        Launcher::BattleNet,
        Launcher::Ea,
        Launcher::Ubisoft,
        Launcher::Lutris,
        Launcher::Heroic,
        Launcher::MacAppStore,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Launcher::Steam => "steam",
            Launcher::Epic => "epic",
            Launcher::Gog => "gog",
            Launcher::BattleNet => "battlenet",
            Launcher::Ea => "ea",
            Launcher::Ubisoft => "ubisoft",
            Launcher::Lutris => "lutris",
            Launcher::Heroic => "heroic",
            Launcher::MacAppStore => "mac_app_store",
        }
    }

    pub fn parse(s: &str) -> Option<Launcher> {
        Launcher::ALL.into_iter().find(|l| l.as_str() == s)
    }

    /// Le nom affiché, tel que ses joueurs l'écrivent : un nom propre, le
    /// même dans toutes les langues.
    pub fn display_name(self) -> &'static str {
        match self {
            Launcher::Steam => "Steam",
            Launcher::Epic => "Epic Games Store",
            Launcher::Gog => "GOG",
            Launcher::BattleNet => "Battle.net",
            Launcher::Ea => "EA app",
            Launcher::Ubisoft => "Ubisoft Connect",
            Launcher::Lutris => "Lutris",
            Launcher::Heroic => "Heroic",
            Launcher::MacAppStore => "Mac App Store",
        }
    }
}

/// D'où vient le lien entre un jeu et un identifiant externe (`game_source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Launcher(Launcher),
    /// Catalogue embarqué de jeux connus (research.md R8, règle 3).
    Catalog,
    Emulator,
    /// Ajouté par l'utilisateur (« C'est un jeu »).
    Manual,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::Launcher(l) => l.as_str(),
            SourceKind::Catalog => "catalog",
            SourceKind::Emulator => "emulator",
            SourceKind::Manual => "manual",
        }
    }

    pub fn parse(s: &str) -> Option<SourceKind> {
        match s {
            "catalog" => Some(SourceKind::Catalog),
            "emulator" => Some(SourceKind::Emulator),
            "manual" => Some(SourceKind::Manual),
            _ => Launcher::parse(s).map(SourceKind::Launcher),
        }
    }
}

/// Règle qui a reconnu le programme d'une session (`session.detection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Detection {
    Launcher(Launcher),
    Catalog,
    Emulator,
    /// Indices de jeu (research.md R8, règle 6) : programme non reconnu.
    Heuristic,
    /// Correction de l'utilisateur.
    User,
}

impl Detection {
    /// Forme texte : `launcher:<nom>`, `catalog`, `emulator`, `heuristic`, `user`.
    pub fn to_text(self) -> String {
        match self {
            Detection::Launcher(l) => format!("launcher:{}", l.as_str()),
            Detection::Catalog => "catalog".into(),
            Detection::Emulator => "emulator".into(),
            Detection::Heuristic => "heuristic".into(),
            Detection::User => "user".into(),
        }
    }

    pub fn parse(s: &str) -> Option<Detection> {
        match s {
            "catalog" => Some(Detection::Catalog),
            "emulator" => Some(Detection::Emulator),
            "heuristic" => Some(Detection::Heuristic),
            "user" => Some(Detection::User),
            _ => Launcher::parse(s.strip_prefix("launcher:")?).map(Detection::Launcher),
        }
    }
}

/// État d'un programme (data-model.md, transitions de `program`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProgramState {
    Game,
    Unrecognized,
    Dismissed,
}

impl ProgramState {
    pub fn as_str(self) -> &'static str {
        match self {
            ProgramState::Game => "game",
            ProgramState::Unrecognized => "unrecognized",
            ProgramState::Dismissed => "dismissed",
        }
    }

    pub fn parse(s: &str) -> Option<ProgramState> {
        [
            ProgramState::Game,
            ProgramState::Unrecognized,
            ProgramState::Dismissed,
        ]
        .into_iter()
        .find(|p| p.as_str() == s)
    }
}

/// Précision d'une mesure (FR-056) : `Degraded` quand le premier plan ou
/// l'activité n'ont pas pu être observés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Precision {
    Full,
    Degraded,
}

impl Precision {
    pub fn as_str(self) -> &'static str {
        match self {
            Precision::Full => "full",
            Precision::Degraded => "degraded",
        }
    }

    pub fn parse(s: &str) -> Option<Precision> {
        match s {
            "full" => Some(Precision::Full),
            "degraded" => Some(Precision::Degraded),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_round_trips_through_its_text() {
        for l in Launcher::ALL {
            assert_eq!(Launcher::parse(l.as_str()), Some(l));
            let d = Detection::Launcher(l);
            assert_eq!(Detection::parse(&d.to_text()), Some(d));
            let s = SourceKind::Launcher(l);
            assert_eq!(SourceKind::parse(s.as_str()), Some(s));
        }
        for d in [
            Detection::Catalog,
            Detection::Emulator,
            Detection::Heuristic,
            Detection::User,
        ] {
            assert_eq!(Detection::parse(&d.to_text()), Some(d));
        }
        for s in [
            SourceKind::Catalog,
            SourceKind::Emulator,
            SourceKind::Manual,
        ] {
            assert_eq!(SourceKind::parse(s.as_str()), Some(s));
        }
        for p in [
            ProgramState::Game,
            ProgramState::Unrecognized,
            ProgramState::Dismissed,
        ] {
            assert_eq!(ProgramState::parse(p.as_str()), Some(p));
        }
        for p in [Precision::Full, Precision::Degraded] {
            assert_eq!(Precision::parse(p.as_str()), Some(p));
        }
    }

    #[test]
    fn unknown_text_is_rejected() {
        assert_eq!(Launcher::parse("xbox"), None);
        assert_eq!(Detection::parse("launcher:xbox"), None);
        assert_eq!(Detection::parse("steam"), None);
        assert_eq!(SourceKind::parse(""), None);
    }
}
