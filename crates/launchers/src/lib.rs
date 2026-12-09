//! Catalogues des launchers (contracts/platform.md, research.md R7).
//!
//! Chaque launcher a son module, qui lit des fichiers locaux et rend les
//! jeux installés et le temps déjà joué (types de `tdj_core::launcher`). Ils
//! ne touchent ni au réseau ni aux processus. Un launcher absent ou
//! illisible rend une erreur que l'appelant ignore sans message (FR-032).

use std::fmt;
use std::io;
use std::path::PathBuf;

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

pub mod battlenet;
pub mod ea;
pub mod epic;
pub mod gog;
pub mod registry;
pub mod steam;
pub mod ubisoft;
mod uninstall;
mod vdf;

/// Pourquoi un catalogue n'a rien rendu.
#[derive(Debug)]
pub enum CatalogError {
    /// Le launcher n'est pas installé : aucun de ses fichiers n'existe.
    NotInstalled,
    /// Un fichier attendu n'a pas pu être lu.
    Io { path: PathBuf, source: io::Error },
    /// Un fichier a un format inattendu.
    Format { path: PathBuf, message: String },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogError::NotInstalled => write!(f, "launcher absent"),
            CatalogError::Io { path, source } => write!(f, "{} : {source}", path.display()),
            CatalogError::Format { path, message } => {
                write!(f, "{} : {message}", path.display())
            }
        }
    }
}

impl std::error::Error for CatalogError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CatalogError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Un launcher dont on lit les fichiers locaux.
pub trait LauncherCatalog {
    fn launcher(&self) -> Launcher;
    /// Erreur de lecture = launcher absent ou illisible : ignoré sans
    /// message (FR-032).
    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError>;
    /// Temps connu du launcher, pour l'import unique du premier lancement
    /// (FR-032).
    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError>;
}

/// Les catalogues des launchers de ce système.
pub fn system_catalogs() -> Vec<Box<dyn LauncherCatalog>> {
    let mut catalogs: Vec<Box<dyn LauncherCatalog>> = vec![Box::new(steam::Steam::system())];
    if cfg!(windows) {
        catalogs.push(Box::new(epic::Epic::system()));
        catalogs.push(Box::new(gog::Gog::system()));
        catalogs.push(Box::new(battlenet::BattleNet::system()));
        catalogs.push(Box::new(ea::Ea::system()));
        catalogs.push(Box::new(ubisoft::Ubisoft::system()));
    }
    catalogs
}
