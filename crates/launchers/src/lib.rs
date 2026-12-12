//! Catalogues des launchers (contracts/platform.md, research.md R7).
//!
//! Chaque launcher a son module, qui lit ses fichiers locaux ou, sous
//! Windows, le registre, et rend les jeux installés et le temps déjà joué
//! (types de `tdj_core::launcher`). Ils ne touchent ni au réseau ni aux
//! processus. Un launcher absent ou illisible rend une erreur que
//! l'appelant ignore sans message (FR-032).

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

pub mod battlenet;
pub mod ea;
pub mod epic;
pub mod gog;
pub mod heroic;
pub mod lutris;
pub mod mac_app_store;
pub mod registry;
pub mod steam;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod ubisoft;
mod uninstall;
mod vdf;

/// Pourquoi un catalogue n'a rien rendu.
#[derive(Debug)]
pub enum CatalogError {
    /// Le launcher n'est pas installé, ou aucun jeu n'y est inscrit.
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
    /// (FR-032). Par défaut, aucun.
    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

/// Les catalogues des launchers de ce système. L'ordre compte : quand deux
/// launchers déclarent le même dossier (un jeu Ubisoft acheté sur Steam),
/// le premier l'emporte, donc les boutiques avant les launchers d'éditeur.
pub fn system_catalogs() -> Vec<Box<dyn LauncherCatalog>> {
    let mut catalogs: Vec<Box<dyn LauncherCatalog>> = vec![
        Box::new(steam::Steam::system()),
        Box::new(heroic::Heroic::system()),
    ];
    if cfg!(all(unix, not(target_os = "macos"))) {
        catalogs.push(Box::new(lutris::Lutris::system()));
    }
    if cfg!(target_os = "macos") {
        catalogs.push(Box::new(mac_app_store::MacAppStore::system()));
    }
    if cfg!(windows) {
        catalogs.push(Box::new(epic::Epic::system()));
        catalogs.push(Box::new(gog::Gog::system()));
        catalogs.push(Box::new(battlenet::CATALOG));
        catalogs.push(Box::new(ea::CATALOG));
        catalogs.push(Box::new(ubisoft::CATALOG));
    }
    catalogs
}

/// La jaquette qu'un launcher a déjà téléchargée sur cette machine pour son
/// jeu `external_id` : Lutris et Heroic en gardent une, sans qu'il faille la
/// demander à Internet (research.md R11). Rien pour les autres launchers.
pub fn local_cover(launcher: Launcher, external_id: &str) -> Option<PathBuf> {
    match launcher {
        Launcher::Lutris if cfg!(all(unix, not(target_os = "macos"))) => {
            lutris::Lutris::system().cover(external_id)
        }
        Launcher::Heroic => heroic::Heroic::system().cover(external_id),
        _ => None,
    }
}

/// Un chemin tel que l'écrivent les installeurs : entre guillemets ou non,
/// avec ou sans séparateur final. Vide, il n'en est pas un.
fn installer_path(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').trim_end_matches(['/', '\\']);
    (!text.is_empty()).then(|| PathBuf::from(text))
}

/// L'exécutable qu'un launcher déclare : absolu, ou relatif au dossier du
/// jeu quand il en a un.
fn launcher_executable(dir: Option<&Path>, exe: &str) -> Option<PathBuf> {
    let exe = installer_path(exe)?;
    match dir {
        Some(dir) => Some(dir.join(exe)),
        // `has_root` : un chemin d'un autre OS (tests) compte aussi.
        None => exe.has_root().then_some(exe),
    }
}

/// Un exécutable qui lance autre chose (un jeu Flatpak, un script) : le
/// déclarer ferait compter comme ce jeu tout ce qu'il lance d'autre. Un jeu
/// ajouté à la main dans Heroic ou Lutris le désigne parfois.
fn is_generic_runner(exe: &Path) -> bool {
    const RUNNERS: [&str; 17] = [
        "flatpak",
        "snap",
        "env",
        "sh",
        "bash",
        "dash",
        "zsh",
        "python",
        "python3",
        "java",
        "wine",
        "wine64",
        "proton",
        "umu-run",
        "gamescope",
        "gamemoderun",
        "xdg-open",
    ];
    exe.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| RUNNERS.contains(&name.to_ascii_lowercase().as_str()))
}
