//! Catalogue EA (T027, research.md R7) : l'app EA inscrit ses jeux parmi les
//! entrées de désinstallation, éditeur « Electronic Arts ». Steam en fait
//! autant pour les jeux EA qu'il installe (`Steam App <id>`) : ceux-là
//! restent à Steam. L'app EA ne garde pas de temps de jeu en local.
//!
//! À vérifier sur matériel : l'app EA change souvent ; un jeu qu'elle
//! n'inscrit pas ainsi reste reconnu par les règles générales (R8).

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;

use crate::registry::{Registry, RegistryCatalog};
use crate::uninstall::{self, Entry};

/// L'app elle-même, sous ses noms successifs.
const APPS: [&str; 3] = ["EA app", "EA Desktop", "Origin"];

pub const CATALOG: RegistryCatalog = RegistryCatalog::new(Launcher::Ea, games);

/// Les jeux que l'app EA a inscrits dans `registry`.
pub fn games(registry: &dyn Registry) -> Vec<InstalledGame> {
    uninstall::entries(registry)
        .into_iter()
        .filter_map(game)
        .collect()
}

fn game(entry: Entry) -> Option<InstalledGame> {
    let by_ea = entry
        .publisher
        .as_deref()
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("Electronic Arts"));
    let by_steam = entry
        .key
        .get(..10)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Steam App "))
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
