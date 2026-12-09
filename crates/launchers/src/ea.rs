//! Catalogue EA (T027, research.md R7) : l'app EA inscrit ses jeux parmi les
//! entrées de désinstallation, éditeur « Electronic Arts ». Steam en fait
//! autant pour les jeux EA qu'il installe (`Steam App <id>`) : ceux-là
//! restent à Steam. L'app EA ne garde pas de temps de jeu en local.
//!
//! À vérifier sur matériel : l'app EA change souvent ; un jeu qu'elle
//! n'inscrit pas ainsi reste reconnu par les règles générales (R8).

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::registry::{Registry, SystemRegistry};
use crate::uninstall::{self, Entry};
use crate::{CatalogError, LauncherCatalog};

/// L'app elle-même, sous ses noms successifs.
const APPS: [&str; 3] = ["EA app", "EA Desktop", "Origin"];

#[derive(Debug, Clone, Default)]
pub struct Ea<R = SystemRegistry> {
    registry: R,
}

impl Ea {
    pub fn system() -> Ea {
        Ea::default()
    }
}

impl<R: Registry> Ea<R> {
    pub fn new(registry: R) -> Ea<R> {
        Ea { registry }
    }
}

impl<R: Registry> LauncherCatalog for Ea<R> {
    fn launcher(&self) -> Launcher {
        Launcher::Ea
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
    let by_ea = entry
        .publisher
        .as_deref()
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("Electronic Arts"));
    let by_steam = entry.key.starts_with("Steam App ")
        || entry
            .uninstall
            .as_deref()
            .is_some_and(|command| command.contains("steam://"));
    let the_app = APPS.iter().any(|app| entry.name.eq_ignore_ascii_case(app));
    if !by_ea || by_steam || the_app {
        return None;
    }
    Some(InstalledGame {
        launcher: Launcher::Ea,
        external_id: entry.key,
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
    fn ea_app_games_and_not_those_of_steam() {
        let registry = RegFile::parse(include_str!("../../../tests/fixtures/ea/uninstall.reg"));
        let games = Ea::new(registry).installed_games().unwrap();
        assert_eq!(
            games,
            [InstalledGame {
                launcher: Launcher::Ea,
                external_id: "{6A0C1D2E-0000-4C3B-9A8E-1F2E3D4C5B6A}".to_owned(),
                name: "Course Lointaine".to_owned(),
                install_dirs: vec![PathBuf::from(r"C:\Program Files\EA Games\Course Lointaine")],
                executables: Vec::new(),
            }]
        );
    }
}
