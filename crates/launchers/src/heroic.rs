//! Catalogue Heroic Games Launcher (T029, research.md R7), sur les trois
//! OS. Heroic installe des jeux Epic (par Legendary), GOG, et des jeux
//! ajoutés à la main ; ses fichiers sont dans son dossier de configuration :
//!
//! - Epic : `legendaryConfig/legendary/installed.json`, un objet par
//!   `app_name` (`title`, `install_path`, `executable` relatif, `is_dlc`) ;
//! - GOG : `gog_store/installed.json` (`installed` : `appName`,
//!   `install_path`, `executable`, `is_dlc`), les noms venant de
//!   `store_cache/gog_library.json` (`games` : `app_name`, `title`), à
//!   défaut du dossier ;
//! - ajoutés à la main : `sideload_apps/library.json` (`games` :
//!   `app_name`, `title`, `install.executable`). Heroic leur donne pour
//!   dossier celui de l'exécutable, souvent `/usr/bin` ou `/Applications` :
//!   seul l'exécutable (ou le paquet `.app`) est déclaré, s'il n'en lance pas un autre
//!   (`flatpak`, un shell). Un jeu de navigateur n'en a pas et n'est pas
//!   rendu.
//!
//! Le temps déjà joué est dans `store/timestamp.json`, en minutes
//! (`totalPlayed`) par `app_name`, pour tous les jeux que Heroic a lancés :
//! seul celui des jeux rendus ici est importé.
//!
//! Jaquettes : la grille de Heroic montre l'image `art_square` de ses
//! bibliothèques (`store_cache/legendary_library.json`, clé `library` ;
//! `store_cache/gog_library.json` et `sideload_apps/library.json`, clé
//! `games`), suivie de `?h=400&resize=1&w=300` pour un jeu Epic. Il la garde
//! dans `images-cache`, sous l'empreinte SHA-256 de cette adresse, en
//! hexadécimal et sans extension.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

mod library;

use crate::{
    CatalogError, LauncherCatalog, installer_path, is_generic_runner, launcher_executable,
};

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

    /// La jaquette que Heroic a déjà en cache pour le jeu `app_name`, dans le
    /// premier dossier qui en a une.
    pub fn cover(&self, app_name: &str) -> Option<PathBuf> {
        self.roots.iter().find_map(|root| cover(root, app_name))
    }

    /// Les jeux de chaque dossier qui existe, avec ce dossier ; un jeu déjà
    /// vu dans un dossier précédent est sauté.
    fn games(&self) -> Result<Vec<(InstalledGame, &Path)>, CatalogError> {
        let mut games = Vec::new();
        let mut seen = BTreeSet::new();
        for root in self.roots.iter().filter(|root| root.is_dir()) {
            for game in epic(root)
                .into_iter()
                .chain(gog(root))
                .chain(sideloaded(root))
            {
                if seen.insert(game.external_id.clone()) {
                    games.push((game, root.as_path()));
                }
            }
        }
        if games.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        Ok(games)
    }
}

impl LauncherCatalog for Heroic {
    fn launcher(&self) -> Launcher {
        Launcher::Heroic
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        Ok(self.games()?.into_iter().map(|(game, _)| game).collect())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        let mut played: BTreeMap<&Path, BTreeMap<String, Played>> = BTreeMap::new();
        Ok(self
            .games()?
            .into_iter()
            .filter_map(|(game, root)| {
                let minutes = played
                    .entry(root)
                    .or_insert_with(|| read(&root.join("store/timestamp.json")).unwrap_or_default())
                    .get(&game.external_id)?
                    .total_played
                    .filter(|m| *m > 0.0)?;
                Some(PriorPlaytime {
                    launcher: Launcher::Heroic,
                    total: Duration::try_from_secs_f64(minutes * 60.0).ok()?,
                    external_id: game.external_id,
                })
            })
            .collect())
    }
}

/// Les bibliothèques de Heroic, la clé de leur liste de jeux, et ce que sa
/// grille ajoute à l'adresse d'une jaquette.
const LIBRARIES: [(&str, &str, &str); 3] = [
    (
        "store_cache/legendary_library.json",
        "library",
        "?h=400&resize=1&w=300",
    ),
    ("store_cache/gog_library.json", "games", ""),
    ("sideload_apps/library.json", "games", ""),
];

fn cover(root: &Path, app_name: &str) -> Option<PathBuf> {
    LIBRARIES.into_iter().find_map(|(file, key, grid)| {
        let art = library::listed(&root.join(file), key)
            .into_iter()
            .find(|game| game.app_name.as_deref() == Some(app_name))?
            .art_square
            .filter(|url| url.starts_with("http"))?;
        let digest = Sha256::digest(format!("{art}{grid}"));
        let name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = root.join("images-cache").join(name);
        path.is_file().then_some(path)
    })
}

/// La valeur `key` du fichier JSON `file` de Heroic.
fn field(root: &Path, file: &str, key: &str) -> Option<Value> {
    read::<Value>(&root.join(file)).and_then(|mut v| v.get_mut(key).map(Value::take))
}

/// Un fichier JSON de Heroic ; absent, vide (`null`) ou abîmé, il ne dit
/// rien, comme pour Heroic.
fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<Option<T>>(&text).ok().flatten()
}

/// Les entrées d'un objet ou d'un tableau JSON ; une entrée abîmée ne cache
/// pas les autres.
fn entries<T: DeserializeOwned>(value: Option<Value>) -> Vec<T> {
    let values: Vec<Value> = match value {
        Some(Value::Object(map)) => map.into_iter().map(|(_, v)| v).collect(),
        Some(Value::Array(list)) => list,
        _ => Vec::new(),
    };
    values
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect()
}

/// Un jeu installé par Legendary ou par GOG.
#[derive(Deserialize)]
struct Installed {
    #[serde(alias = "appName")]
    app_name: String,
    #[serde(default)]
    title: Option<String>,
    install_path: String,
    #[serde(default)]
    executable: String,
    #[serde(default)]
    is_dlc: bool,
}

impl Installed {
    /// Nommé par son titre, à défaut par `titles`, à défaut par son dossier.
    fn game(self, titles: &BTreeMap<String, String>) -> Option<InstalledGame> {
        let install = installer_path(&self.install_path)?;
        let name = [self.title, titles.get(&self.app_name).cloned()]
            .into_iter()
            .flatten()
            .chain(
                install
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned()),
            )
            .map(|n| n.trim().to_owned())
            .find(|n| !n.is_empty())?;
        if self.is_dlc || self.app_name.trim().is_empty() {
            return None;
        }
        Some(InstalledGame {
            launcher: Launcher::Heroic,
            executables: launcher_executable(Some(&install), &self.executable)
                .into_iter()
                .collect(),
            external_id: self.app_name,
            name,
            install_dirs: vec![install],
        })
    }
}

fn epic(root: &Path) -> Vec<InstalledGame> {
    let installed = read(&root.join("legendaryConfig/legendary/installed.json"));
    entries::<Installed>(installed)
        .into_iter()
        .filter_map(|game| game.game(&BTreeMap::new()))
        .collect()
}

fn gog(root: &Path) -> Vec<InstalledGame> {
    let installed = entries::<Installed>(field(root, "gog_store/installed.json", "installed"));
    // La bibliothèque compte aussi les jeux non installés : rien à y
    // chercher sans jeu installé.
    if installed.is_empty() {
        return Vec::new();
    }
    let titles: BTreeMap<String, String> =
        library::listed(&root.join("store_cache/gog_library.json"), "games")
            .into_iter()
            .filter_map(|game| Some((game.app_name?, game.title?)))
            .collect();
    installed
        .into_iter()
        .filter_map(|game| game.game(&titles))
        .collect()
}

#[derive(Deserialize)]
struct Sideloaded {
    app_name: String,
    #[serde(default)]
    title: String,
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
}

fn sideloaded(root: &Path) -> Vec<InstalledGame> {
    entries::<Sideloaded>(field(root, "sideload_apps/library.json", "games"))
        .into_iter()
        .filter(|game| game.is_installed && !game.title.trim().is_empty())
        .filter_map(|game| {
            let executable = launcher_executable(None, game.install.executable.as_deref()?)
                .filter(|exe| !is_generic_runner(exe))?;
            // Sous macOS, Heroic garde le paquet `.app`, qui est un dossier.
            let bundle = executable
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("app"));
            let (install_dirs, executables) = if bundle {
                (vec![executable], Vec::new())
            } else {
                (Vec::new(), vec![executable])
            };
            Some(InstalledGame {
                launcher: Launcher::Heroic,
                external_id: game.app_name,
                name: game.title.trim().to_owned(),
                install_dirs,
                executables,
            })
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Played {
    #[serde(default)]
    total_played: Option<f64>,
}
