//! Les amis vus dans une partie (specs/002-amis-de-jeu).
//!
//! Le launcher dit où joue chacun : un salon, un serveur, ou rien. Deux
//! joueurs sont ensemble quand ils partagent l'un ou l'autre ([`Tie`]).

use serde::{Deserialize, Serialize};

/// Où un joueur se trouve dans son jeu, d'après son launcher.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place {
    pub lobby: Option<u64>,
    /// Adresse et port.
    pub server: Option<(u32, u16)>,
}

impl Place {
    pub fn is_known(&self) -> bool {
        self.lobby.is_some() || self.server.is_some()
    }
}

/// Ce que le launcher permet de dire d'un ami lancé sur le même jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tie {
    /// Même salon ou même serveur.
    Together,
    /// Rien ne permet de trancher : ni salon ni serveur commun, et pas deux
    /// serveurs connus à comparer.
    Possible,
}

impl Tie {
    /// `None` : ils sont sur deux serveurs différents, donc pas ensemble.
    /// Deux salons différents ne le disent pas : un jeu peut garder un salon
    /// par joueur ou par escouade dans une même partie (WARDOGS,
    /// specs/002-amis-de-jeu/research.md, R2).
    pub fn between(mine: &Place, theirs: &Place) -> Option<Tie> {
        let lobby = mine.lobby.zip(theirs.lobby).map(|(a, b)| a == b);
        let server = mine.server.zip(theirs.server).map(|(a, b)| a == b);
        match (lobby, server) {
            (Some(true), _) | (_, Some(true)) => Some(Tie::Together),
            (_, Some(false)) => None,
            (_, None) => Some(Tie::Possible),
        }
    }
}

/// Un ami lancé sur le même jeu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    /// Son identifiant chez le launcher.
    pub external_id: String,
    pub name: String,
    pub tie: Tie,
}

/// Un relevé : le jeu en cours et les amis qui s'y trouvent. Les amis qui
/// jouent à autre chose n'y sont pas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    /// Identifiant Steam du jeu en cours.
    pub app: u32,
    /// Le jeu dit où est le joueur : sans cela, personne ne peut être vu
    /// avec lui, et l'absence d'ami ne veut rien dire.
    pub placed: bool,
    pub friends: Vec<Friend>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(lobby: u64, server: u32) -> Place {
        Place {
            lobby: (lobby != 0).then_some(lobby),
            server: (server != 0).then_some((server, 27015)),
        }
    }

    #[test]
    fn friends_are_together_only_in_a_shared_lobby_or_server() {
        let together = Some(Tie::Together);
        let possible = Some(Tie::Possible);
        for (mine, theirs, tie) in [
            (place(1, 0), place(1, 0), together),
            // Chacun son salon, sans serveur pour trancher.
            (place(1, 0), place(2, 0), possible),
            (place(0, 7), place(0, 7), together),
            (place(0, 7), place(0, 8), None),
            // Deux escouades, chacune son salon, sur le même serveur.
            (place(1, 7), place(2, 7), together),
            (place(1, 7), place(2, 8), None),
            (place(1, 7), place(2, 0), possible),
            // Un endroit inconnu, ou de deux sortes : on ne sait pas.
            (place(0, 0), place(0, 0), possible),
            (place(1, 0), place(0, 0), possible),
            (place(0, 0), place(2, 0), possible),
            (place(1, 0), place(0, 7), possible),
        ] {
            assert_eq!(Tie::between(&mine, &theirs), tie, "{mine:?} {theirs:?}");
        }
    }
}
