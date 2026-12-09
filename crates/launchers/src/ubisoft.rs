//! Catalogue Ubisoft Connect (T027, research.md R7) : chaque jeu installé a
//! son dossier sous `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`
//! (`InstallDir`, écrit avec des `/`), et son nom dans l'entrée de
//! désinstallation `Uplay Install <id>`. Sans elle, le nom du dossier en
//! tient lieu. Ubisoft Connect ne garde pas de temps de jeu en local.

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::registry::{Registry, SystemRegistry};
use crate::uninstall::{self, dir};
use crate::{CatalogError, LauncherCatalog};

const INSTALLS: &str = r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";

#[derive(Debug, Clone, Default)]
pub struct Ubisoft<R = SystemRegistry> {
    registry: R,
}

impl Ubisoft {
    pub fn system() -> Ubisoft {
        Ubisoft::default()
    }
}

impl<R: Registry> Ubisoft<R> {
    pub fn new(registry: R) -> Ubisoft<R> {
        Ubisoft { registry }
    }
}

impl<R: Registry> LauncherCatalog for Ubisoft<R> {
    fn launcher(&self) -> Launcher {
        Launcher::Ubisoft
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let ids = self.registry.subkeys(INSTALLS);
        if ids.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        let entries = uninstall::entries(&self.registry);
        Ok(ids
            .into_iter()
            .filter_map(|id| {
                let install = self
                    .registry
                    .string(&format!(r"{INSTALLS}\{id}"), "InstallDir")
                    .and_then(|d| dir(&d))?;
                let uninstall_key = format!("Uplay Install {id}");
                let name = entries
                    .iter()
                    .find(|entry| entry.key.eq_ignore_ascii_case(&uninstall_key))
                    .map(|entry| entry.name.clone())
                    .or_else(|| folder_name(&install))?;
                Some(InstalledGame {
                    launcher: Launcher::Ubisoft,
                    external_id: id,
                    name,
                    install_dirs: vec![install],
                    executables: Vec::new(),
                })
            })
            .collect())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

/// Dernier morceau du chemin, quel que soit son séparateur.
fn folder_name(dir: &std::path::Path) -> Option<String> {
    dir.to_str()?
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::registry::RegFile;

    #[test]
    fn games_named_by_their_uninstall_entry_or_their_folder() {
        let registry = RegFile::parse(include_str!("../../../tests/fixtures/ubisoft/installs.reg"));
        let games = Ubisoft::new(registry).installed_games().unwrap();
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
                    "4311",
                    "Les Rives d'Argent",
                    &[PathBuf::from(
                        "C:/Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Les Rives d'Argent"
                    )][..]
                ),
                (
                    "5595",
                    "Cap Horizon",
                    &[PathBuf::from("D:/Ubisoft/Cap Horizon")][..]
                ),
            ]
        );
    }
}
