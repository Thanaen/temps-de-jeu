//! Catalogue GOG (T027, research.md R7) : GOG Galaxy et les installeurs
//! hors ligne inscrivent chaque jeu sous
//! `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` (`gameName`, `path`,
//! `exe`). Un contenu additionnel y renvoie à son jeu par `dependsOn`. Le
//! temps déjà joué, dans la base de GOG Galaxy (`galaxy-2.0.db`), n'est pas
//! encore importé.

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::registry::{Registry, SystemRegistry};
use crate::uninstall::dir;
use crate::{CatalogError, LauncherCatalog};

const GAMES: &str = r"HKLM\SOFTWARE\WOW6432Node\GOG.com\Games";

#[derive(Debug, Clone, Default)]
pub struct Gog<R = SystemRegistry> {
    registry: R,
}

impl Gog {
    pub fn system() -> Gog {
        Gog::default()
    }
}

impl<R: Registry> Gog<R> {
    pub fn new(registry: R) -> Gog<R> {
        Gog { registry }
    }
}

impl<R: Registry> LauncherCatalog for Gog<R> {
    fn launcher(&self) -> Launcher {
        Launcher::Gog
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let keys = self.registry.subkeys(GAMES);
        if keys.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        Ok(keys
            .into_iter()
            .filter_map(|key| {
                let path = format!(r"{GAMES}\{key}");
                let value = |name| self.registry.string(&path, name);
                if value("dependsOn").is_some_and(|parent| !parent.trim().is_empty()) {
                    return None;
                }
                let name = value("gameName").filter(|n| !n.trim().is_empty())?;
                let install = value("path").and_then(|p| dir(&p))?;
                Some(InstalledGame {
                    launcher: Launcher::Gog,
                    external_id: value("gameID").unwrap_or(key),
                    name: name.trim().to_owned(),
                    install_dirs: vec![install],
                    executables: value("exe").and_then(|e| dir(&e)).into_iter().collect(),
                })
            })
            .collect())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::registry::RegFile;

    #[test]
    fn games_but_not_their_extras() {
        let registry = RegFile::parse(include_str!("../../../tests/fixtures/gog/games.reg"));
        let games = Gog::new(registry).installed_games().unwrap();
        assert_eq!(
            games,
            [InstalledGame {
                launcher: Launcher::Gog,
                external_id: "1207658924".to_owned(),
                name: "Planète Lointaine".to_owned(),
                install_dirs: vec![PathBuf::from(r"D:\GOG Games\Planete Lointaine")],
                executables: vec![PathBuf::from(
                    r"D:\GOG Games\Planete Lointaine\bin\planete.exe"
                )],
            }]
        );
    }

    #[test]
    fn without_its_key_gog_is_not_installed() {
        let games = Gog::new(RegFile::default()).installed_games();
        assert!(matches!(games, Err(CatalogError::NotInstalled)));
    }
}
