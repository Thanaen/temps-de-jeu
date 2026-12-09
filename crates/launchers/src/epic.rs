//! Catalogue Epic Games (T027, research.md R7) : un manifeste JSON `*.item`
//! par jeu installé dans
//! `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests` (`AppName`,
//! `DisplayName`, `InstallLocation`, `LaunchExecutable`). Les contenus
//! additionnels (`MainGameAppName` d'un autre), les installations en cours
//! et ce qui n'est pas un jeu (Unreal Engine) sont écartés. Le temps déjà
//! joué n'est connu que des serveurs d'Epic : il n'est pas importé.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::uninstall::dir;
use crate::{CatalogError, LauncherCatalog};

#[derive(Debug, Clone)]
pub struct Epic {
    manifests: Option<PathBuf>,
}

impl Epic {
    /// Les manifestes dans ce dossier (tests).
    pub fn new(manifests: PathBuf) -> Epic {
        Epic {
            manifests: Some(manifests),
        }
    }

    /// Sous Windows, d'après `%ProgramData%` ; ailleurs, aucun.
    pub fn system() -> Epic {
        let program_data = std::env::var_os("ProgramData").filter(|_| cfg!(windows));
        Epic {
            manifests: program_data
                .map(|dir| PathBuf::from(dir).join(r"Epic\EpicGamesLauncher\Data\Manifests")),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    app_name: String,
    display_name: String,
    install_location: String,
    #[serde(default)]
    launch_executable: String,
    #[serde(default)]
    main_game_app_name: Option<String>,
    #[serde(default)]
    app_categories: Option<Vec<String>>,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

impl LauncherCatalog for Epic {
    fn launcher(&self) -> Launcher {
        Launcher::Epic
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let dir = self.manifests.as_ref().ok_or(CatalogError::NotInstalled)?;
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Err(CatalogError::NotInstalled);
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("item"))
            })
            .collect();
        paths.sort();
        // Un manifeste illisible ne cache pas les autres jeux.
        Ok(paths.iter().filter_map(|path| game(path)).collect())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

fn game(path: &Path) -> Option<InstalledGame> {
    let text = std::fs::read_to_string(path).ok()?;
    let manifest: Manifest = serde_json::from_str(&text).ok()?;
    let extra = manifest
        .main_game_app_name
        .as_deref()
        .is_some_and(|main| !main.is_empty() && main != manifest.app_name);
    let not_a_game = manifest
        .app_categories
        .as_ref()
        .is_some_and(|categories| !categories.iter().any(|c| c == "games"));
    if manifest.incomplete || extra || not_a_game || manifest.display_name.trim().is_empty() {
        return None;
    }
    let install = dir(&manifest.install_location)?;
    let executables = Some(manifest.launch_executable.trim())
        .filter(|exe| !exe.is_empty())
        .map(|exe| install.join(exe))
        .into_iter()
        .collect();
    Some(InstalledGame {
        launcher: Launcher::Epic,
        external_id: manifest.app_name,
        name: manifest.display_name.trim().to_owned(),
        install_dirs: vec![install],
        executables,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/epic")
    }

    #[test]
    fn games_but_not_extras_engines_or_unfinished_installs() {
        let games = Epic::new(fixtures()).installed_games().unwrap();
        let install = PathBuf::from(r"C:\Program Files\Epic Games\ValleeBrumeuse");
        assert_eq!(
            games,
            [InstalledGame {
                launcher: Launcher::Epic,
                external_id: "Brume".to_owned(),
                name: "La Vallée brumeuse".to_owned(),
                install_dirs: vec![install.clone()],
                executables: vec![install.join("Vallee/Binaries/Win64/Vallee-Win64-Shipping.exe")],
            }]
        );
    }

    #[test]
    fn without_its_folder_epic_is_not_installed() {
        let games = Epic::new(fixtures().join("absent")).installed_games();
        assert!(matches!(games, Err(CatalogError::NotInstalled)));
    }
}
