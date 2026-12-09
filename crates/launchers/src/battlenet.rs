//! Catalogue Battle.net (T027, research.md R7) : chaque jeu installé a son
//! entrée de désinstallation, que retire `Blizzard Uninstaller.exe` avec
//! l'identifiant du jeu (`--uid=fenris`). L'app Battle.net elle-même a son
//! propre désinstalleur. Battle.net ne garde pas de temps de jeu en local.

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::registry::{Registry, SystemRegistry};
use crate::uninstall::{self, Entry};
use crate::{CatalogError, LauncherCatalog};

#[derive(Debug, Clone, Default)]
pub struct BattleNet<R = SystemRegistry> {
    registry: R,
}

impl BattleNet {
    pub fn system() -> BattleNet {
        BattleNet::default()
    }
}

impl<R: Registry> BattleNet<R> {
    pub fn new(registry: R) -> BattleNet<R> {
        BattleNet { registry }
    }
}

impl<R: Registry> LauncherCatalog for BattleNet<R> {
    fn launcher(&self) -> Launcher {
        Launcher::BattleNet
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let games: Vec<InstalledGame> = uninstall::entries(&self.registry)
            .into_iter()
            .filter_map(game)
            .collect();
        if games.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        Ok(games)
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::registry::RegFile;

    #[test]
    fn games_by_their_blizzard_id() {
        let registry = RegFile::parse(include_str!(
            "../../../tests/fixtures/battlenet/uninstall.reg"
        ));
        let games = BattleNet::new(registry).installed_games().unwrap();
        let found: Vec<(&str, &str, &[PathBuf])> = games
            .iter()
            .map(|g| {
                (
                    g.external_id.as_str(),
                    g.name.as_str(),
                    g.install_dirs.as_slice(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                (
                    "fenris",
                    "Diablo IV",
                    &[PathBuf::from(r"C:\Program Files (x86)\Diablo IV")][..]
                ),
                (
                    "wow",
                    "World of Warcraft",
                    &[PathBuf::from(r"C:\Program Files (x86)\World of Warcraft")][..]
                ),
            ]
        );
    }
}
