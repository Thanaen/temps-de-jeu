//! Catalogue Battle.net (T027, research.md R7) : chaque jeu installé a son
//! entrée de désinstallation, que retire `Blizzard Uninstaller.exe` avec
//! l'identifiant du jeu (`--uid=fenris`). L'app Battle.net elle-même a son
//! propre désinstalleur. Battle.net ne garde pas de temps de jeu en local.

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;

use crate::registry::{Registry, RegistryCatalog};
use crate::uninstall::{self, Entry};

pub const CATALOG: RegistryCatalog = RegistryCatalog::new(Launcher::BattleNet, games);

/// Les jeux que Battle.net a inscrits dans `registry`.
pub fn games(registry: &dyn Registry) -> Vec<InstalledGame> {
    uninstall::entries(registry)
        .into_iter()
        .filter_map(game)
        .collect()
}

fn game(entry: Entry) -> Option<InstalledGame> {
    let command = entry.uninstall?;
    if !command.contains("Blizzard Uninstaller") {
        return None;
    }
    let uid = command
        .split_whitespace()
        .find_map(|arg| arg.trim_matches('"').strip_prefix("--uid="))?
        .to_owned();
    Some(InstalledGame {
        launcher: Launcher::BattleNet,
        external_id: uid,
        name: entry.name,
        install_dirs: vec![entry.location?],
        executables: Vec::new(),
    })
}
