//! Catalogue App Store (T029, research.md R7), sous macOS : une application
//! de `/Applications` achetée sur l'App Store a un reçu
//! (`Contents/_MASReceipt/receipt`), et c'est un jeu quand son
//! `Info.plist` la range dans `public.app-category.games` ou une
//! sous-catégorie `public.app-category.*-games`. L'App Store ne garde pas de
//! temps de jeu.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;

use crate::{CatalogError, LauncherCatalog};

/// Les applications d'un ou plusieurs dossiers.
#[derive(Debug, Clone)]
pub struct MacAppStore {
    folders: Vec<PathBuf>,
}

impl MacAppStore {
    /// Les applications de ces dossiers (tests).
    pub fn new(folders: Vec<PathBuf>) -> MacAppStore {
        MacAppStore { folders }
    }

    /// Sous macOS, `/Applications`, où l'App Store installe ; ailleurs,
    /// aucun.
    pub fn system() -> MacAppStore {
        let folders = if cfg!(target_os = "macos") {
            vec![PathBuf::from("/Applications")]
        } else {
            Vec::new()
        };
        MacAppStore { folders }
    }
}

impl LauncherCatalog for MacAppStore {
    fn launcher(&self) -> Launcher {
        Launcher::MacAppStore
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let mut apps: Vec<PathBuf> = self
            .folders
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("app"))
            })
            .collect();
        apps.sort();
        // Une application illisible ne cache pas les autres jeux.
        let games: Vec<InstalledGame> = apps.iter().filter_map(|app| game(app)).collect();
        if games.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        Ok(games)
    }
}

#[derive(Deserialize)]
struct InfoPlist {
    #[serde(rename = "CFBundleIdentifier")]
    identifier: String,
    #[serde(rename = "CFBundleExecutable")]
    executable: Option<String>,
    #[serde(rename = "CFBundleDisplayName")]
    display_name: Option<String>,
    #[serde(rename = "CFBundleName")]
    name: Option<String>,
    #[serde(rename = "LSApplicationCategoryType")]
    category: Option<String>,
}

fn game(app: &Path) -> Option<InstalledGame> {
    let contents = app.join("Contents");
    if !contents.join("_MASReceipt/receipt").is_file() {
        return None;
    }
    let info: InfoPlist = plist::from_file(contents.join("Info.plist")).ok()?;
    if !info.category.as_deref().is_some_and(is_game_category) {
        return None;
    }
    let name = [info.display_name, info.name]
        .into_iter()
        .flatten()
        .map(|n| n.trim().to_owned())
        .find(|n| !n.is_empty())
        .or_else(|| Some(app.file_stem()?.to_string_lossy().into_owned()))?;
    Some(InstalledGame {
        launcher: Launcher::MacAppStore,
        external_id: info.identifier,
        name,
        install_dirs: vec![app.to_owned()],
        executables: info
            .executable
            .filter(|e| !e.trim().is_empty())
            .map(|e| contents.join("MacOS").join(e))
            .into_iter()
            .collect(),
    })
}

/// `public.app-category.games`, ou une de ses sous-catégories
/// (`public.app-category.action-games`, `…puzzle-games`).
fn is_game_category(category: &str) -> bool {
    let category = category.trim().to_ascii_lowercase();
    category
        .strip_prefix("public.app-category.")
        .is_some_and(|rest| rest == "games" || rest.ends_with("-games"))
}
