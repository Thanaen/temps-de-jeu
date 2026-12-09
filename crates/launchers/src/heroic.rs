//! Catalogue Heroic Games Launcher (T029, research.md R7), sur les trois
//! OS. Heroic installe des jeux Epic (par Legendary), GOG, et des jeux
//! ajoutés à la main ; ses fichiers sont dans son dossier de configuration :
//!
//! - Epic : `legendaryConfig/legendary/installed.json`, un objet par
//!   `app_name` (`title`, `install_path`, `executable` relatif, `is_dlc`) ;
//! - GOG : `gog_store/installed.json` (`installed` : `appName`,
//!   `install_path`, `executable`, `is_dlc`), les noms venant de
//!   `store_cache/gog_library.json` (`games` : `app_name`, `title`) ;
//! - ajoutés à la main : `sideload_apps/library.json` (`games` :
//!   `app_name`, `title`, `folder_name`, `install.executable`).
//!
//! Le temps déjà joué est dans `store/timestamp.json`, en minutes
//! (`totalPlayed`) par `app_name`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::{CatalogError, LauncherCatalog, installer_path};

/// Heroic, lu depuis un ou plusieurs dossiers de configuration.
#[derive(Debug, Clone)]
pub struct Heroic {
    roots: Vec<PathBuf>,
}

impl Heroic {
    /// Les dossiers de configuration donnés (tests).
    pub fn new(roots: Vec<PathBuf>) -> Heroic {
        Heroic { roots }
    }

    /// Le dossier de configuration de Heroic sur ce système, et celui de sa
    /// version Flatpak sous Linux.
    pub fn system() -> Heroic {
        let mut roots: Vec<PathBuf> = dirs::config_dir()
            .map(|d| d.join("heroic"))
            .into_iter()
            .collect();
        if cfg!(all(unix, not(target_os = "macos")))
            && let Some(home) = dirs::home_dir()
        {
            roots.push(home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"));
        }
        Heroic { roots }
    }

    fn existing_roots(&self) -> impl Iterator<Item = &PathBuf> {
        self.roots.iter().filter(|root| root.is_dir())
    }
}

impl LauncherCatalog for Heroic {
    fn launcher(&self) -> Launcher {
        Launcher::Heroic
    }

    /// Un jeu vu dans deux dossiers n'est rendu qu'une fois, avec le
    /// premier.
    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let mut roots = self.existing_roots().peekable();
        if roots.peek().is_none() {
            return Err(CatalogError::NotInstalled);
        }
        let mut games: Vec<InstalledGame> = Vec::new();
        for root in roots {
            for game in epic(root)
                .into_iter()
                .chain(gog(root))
                .chain(sideloaded(root))
            {
                if !games.iter().any(|g| g.external_id == game.external_id) {
                    games.push(game);
                }
            }
        }
        Ok(games)
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        let mut roots = self.existing_roots().peekable();
        if roots.peek().is_none() {
            return Err(CatalogError::NotInstalled);
        }
        let mut times: BTreeMap<String, Duration> = BTreeMap::new();
        for root in roots {
            let played: BTreeMap<String, Played> =
                read(&root.join("store/timestamp.json")).unwrap_or_default();
            for (app_name, played) in played {
                let Some(minutes) = played.total_played.filter(|m| *m > 0.0) else {
                    continue;
                };
                let total = Duration::try_from_secs_f64(minutes * 60.0).unwrap_or(Duration::MAX);
                times.entry(app_name).or_insert(total);
            }
        }
        Ok(times
            .into_iter()
            .map(|(external_id, total)| PriorPlaytime {
                launcher: Launcher::Heroic,
                external_id,
                total,
            })
            .collect())
    }
}

/// Un fichier JSON de Heroic ; absent, vide (`null`) ou abîmé, il ne dit
/// rien.
fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<Option<T>>(&text).ok().flatten()
}

fn game(
    app_name: String,
    title: &str,
    install: PathBuf,
    executable: Option<PathBuf>,
) -> Option<InstalledGame> {
    let title = title.trim();
    (!title.is_empty() && !app_name.trim().is_empty()).then(|| InstalledGame {
        launcher: Launcher::Heroic,
        external_id: app_name,
        name: title.to_owned(),
        install_dirs: vec![install],
        executables: executable.into_iter().collect(),
    })
}

/// `executable` relatif à `install`, s'il y en a un.
fn under(install: &Path, executable: &str) -> Option<PathBuf> {
    let executable = executable.trim().trim_start_matches(['/', '\\']);
    (!executable.is_empty()).then(|| install.join(executable))
}

#[derive(Deserialize)]
struct LegendaryGame {
    app_name: String,
    #[serde(default)]
    title: String,
    install_path: String,
    #[serde(default)]
    executable: String,
    #[serde(default)]
    is_dlc: bool,
}

fn epic(root: &Path) -> Vec<InstalledGame> {
    let installed: BTreeMap<String, serde_json::Value> =
        read(&root.join("legendaryConfig/legendary/installed.json")).unwrap_or_default();
    installed
        .into_values()
        // Une entrée abîmée ne cache pas les autres jeux.
        .filter_map(|value| serde_json::from_value::<LegendaryGame>(value).ok())
        .filter(|g| !g.is_dlc)
        .filter_map(|g| {
            let install = installer_path(&g.install_path)?;
            let executable = under(&install, &g.executable);
            game(g.app_name, &g.title, install, executable)
        })
        .collect()
}

#[derive(Deserialize)]
struct GogInstalled {
    #[serde(default)]
    installed: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct GogGame {
    #[serde(rename = "appName")]
    app_name: String,
    install_path: String,
    #[serde(default)]
    executable: String,
    #[serde(default)]
    is_dlc: bool,
}

#[derive(Deserialize)]
struct GogLibrary {
    #[serde(default)]
    games: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Titled {
    app_name: String,
    title: String,
}

/// Le nom d'un jeu GOG vient de la bibliothèque, à défaut de son dossier.
fn gog(root: &Path) -> Vec<InstalledGame> {
    let installed: GogInstalled =
        read(&root.join("gog_store/installed.json")).unwrap_or(GogInstalled {
            installed: Vec::new(),
        });
    let titles: BTreeMap<String, String> =
        read::<GogLibrary>(&root.join("store_cache/gog_library.json"))
            .map(|library| library.games)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|value| serde_json::from_value::<Titled>(value).ok())
            .map(|t| (t.app_name, t.title))
            .collect();
    installed
        .installed
        .into_iter()
        .filter_map(|value| serde_json::from_value::<GogGame>(value).ok())
        .filter(|g| !g.is_dlc)
        .filter_map(|g| {
            let install = installer_path(&g.install_path)?;
            let title = titles.get(&g.app_name).cloned().or_else(|| {
                install
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })?;
            let executable = Some(g.executable.trim())
                .filter(|e| !e.is_empty())
                .map(|e| {
                    if Path::new(e).is_absolute() {
                        PathBuf::from(e)
                    } else {
                        install.join(e)
                    }
                });
            game(g.app_name, &title, install, executable)
        })
        .collect()
}

#[derive(Deserialize)]
struct Sideloaded {
    #[serde(default)]
    games: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct SideloadedGame {
    app_name: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    folder_name: Option<String>,
    #[serde(default)]
    install: SideloadedInstall,
    #[serde(default = "yes")]
    is_installed: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize, Default)]
struct SideloadedInstall {
    #[serde(default)]
    executable: Option<String>,
    #[serde(default)]
    install_path: Option<String>,
}

/// Un jeu ajouté à la main a pour dossier celui que Heroic retient
/// (`folder_name`, puis `install.install_path`), à défaut celui de son
/// exécutable. Un jeu de navigateur, sans exécutable ni dossier, n'est pas
/// rendu.
fn sideloaded(root: &Path) -> Vec<InstalledGame> {
    read::<Sideloaded>(&root.join("sideload_apps/library.json"))
        .map(|library| library.games)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| serde_json::from_value::<SideloadedGame>(value).ok())
        .filter(|g| g.is_installed)
        .filter_map(|g| {
            let executable = g.install.executable.as_deref().and_then(installer_path);
            let install = g
                .folder_name
                .as_deref()
                .or(g.install.install_path.as_deref())
                .and_then(installer_path)
                .or_else(|| executable.as_ref()?.parent().map(Path::to_path_buf))?;
            game(g.app_name, &g.title, install, executable)
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Played {
    #[serde(default)]
    total_played: Option<f64>,
}
