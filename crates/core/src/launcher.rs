//! Frontière avec les catalogues de launchers (contracts/platform.md) : ce
//! que `tdj-launchers` produit et que le classement lit.

use std::path::PathBuf;

use crate::model::Launcher;

/// Un jeu installé, tel qu'un launcher le déclare (research.md R7).
///
/// Un catalogue ne déclare que des jeux : les outils que Steam installe comme
/// des applications (Proton, Steam Linux Runtime, Steamworks Common
/// Redistributables) n'en sont pas, et le catalogue les écarte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledGame {
    pub launcher: Launcher,
    pub external_id: String,
    pub name: String,
    pub install_dirs: Vec<PathBuf>,
    /// Exécutables, quand le launcher les connaît.
    pub executables: Vec<PathBuf>,
}

/// Temps de jeu qu'un launcher connaît déjà, pour l'import unique du premier
/// lancement (FR-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorPlaytime {
    pub launcher: Launcher,
    pub external_id: String,
    pub total: std::time::Duration,
}
