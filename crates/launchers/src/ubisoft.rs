//! Catalogue Ubisoft Connect (T027, research.md R7) : chaque jeu installé a
//! son dossier sous `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`
//! (`InstallDir`, écrit avec des `/`), et son nom dans l'entrée de
//! désinstallation `Uplay Install <id>`. Sans elle, le nom du dossier en
//! tient lieu. Ubisoft Connect ne garde pas de temps de jeu en local.
//!
//! Ubisoft Connect inscrit aussi les jeux Ubisoft achetés sur Steam ou Epic,
//! dans leur dossier : `system_catalogs` place Steam et Epic avant lui pour
//! qu'ils les gardent.

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;
use tdj_core::path::ExePath;

use crate::installer_path;
use crate::registry::{Registry, RegistryCatalog};
use crate::uninstall;

const INSTALLS: &str = r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";

pub const CATALOG: RegistryCatalog = RegistryCatalog::new(Launcher::Ubisoft, games);

/// Les jeux qu'Ubisoft Connect a inscrits dans `registry`.
pub fn games(registry: &dyn Registry) -> Vec<InstalledGame> {
    registry
        .subkeys(INSTALLS)
        .into_iter()
        .filter_map(|id| {
            let install = registry
                .string(&format!(r"{INSTALLS}\{id}"), "InstallDir")
                .and_then(|d| installer_path(&d))?;
            let name =
                uninstall::name_of(registry, &format!("Uplay Install {id}")).or_else(|| {
                    let install = install.to_string_lossy();
                    ExePath::parse(&install)
                        .parts()
                        .last()
                        .map(|&n| n.to_owned())
                })?;
            Some(InstalledGame {
                launcher: Launcher::Ubisoft,
                external_id: id,
                name,
                install_dirs: vec![install],
                executables: Vec::new(),
            })
        })
        .collect()
}
