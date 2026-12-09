//! Catalogue GOG (T027, research.md R7) : GOG Galaxy et les installeurs
//! hors ligne inscrivent chaque jeu sous
//! `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` (`gameName`, `path`,
//! `exe`). Un contenu additionnel y renvoie à son jeu par `dependsOn`. Le
//! temps déjà joué, dans la base de GOG Galaxy (`galaxy-2.0.db`), n'est pas
//! encore importé.

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;

use crate::installer_path;
use crate::registry::{Registry, RegistryCatalog};

const GAMES: &str = r"HKLM\SOFTWARE\WOW6432Node\GOG.com\Games";

pub const CATALOG: RegistryCatalog = RegistryCatalog::new(Launcher::Gog, games);

/// Les jeux que GOG a inscrits dans `registry`, sans leurs contenus
/// additionnels.
pub fn games(registry: &dyn Registry) -> Vec<InstalledGame> {
    registry
        .subkeys(GAMES)
        .into_iter()
        .filter_map(|key| {
            let path = format!(r"{GAMES}\{key}");
            let value = |name| {
                registry
                    .string(&path, name)
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty())
            };
            if value("dependsOn").is_some() {
                return None;
            }
            Some(InstalledGame {
                launcher: Launcher::Gog,
                name: value("gameName")?,
                install_dirs: vec![value("path").and_then(|p| installer_path(&p))?],
                executables: value("exe")
                    .and_then(|e| installer_path(&e))
                    .into_iter()
                    .collect(),
                external_id: value("gameID").unwrap_or(key),
            })
        })
        .collect()
}
