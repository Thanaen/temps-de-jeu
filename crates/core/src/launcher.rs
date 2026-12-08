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
/// lancement (FR-032). Ici plutôt que dans `tdj-launchers` pour que le
/// stockage qui l'importe n'en dépende pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorPlaytime {
    pub launcher: Launcher,
    pub external_id: String,
    pub total: std::time::Duration,
}

/// Identifiant Steam d'un processus d'après la ligne de commande de son
/// parent sous Linux : `reaper SteamLaunch AppId=1245620 -- …` (FR-057).
/// L'adaptateur Linux remplit ainsi `ProcessInfo::steam_app_id`.
pub fn steam_app_id_from_cmdline<S: AsRef<str>>(args: &[S]) -> Option<u32> {
    let launch = args.iter().position(|arg| arg.as_ref() == "SteamLaunch")?;
    args[launch + 1..]
        .iter()
        .map(AsRef::as_ref)
        .take_while(|arg| *arg != "--")
        .find_map(|arg| arg.strip_prefix("AppId="))
        .and_then(steam_app_id)
}

/// Identifiant Steam lu dans la variable `SteamAppId` ou dans `AppId=…`.
pub fn steam_app_id(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|id| *id != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_of_a_process_launched_by_steam() {
        let cmdline: Vec<&str> = include_str!("../../../tests/fixtures/steam/reaper-cmdline.txt")
            .lines()
            .collect();
        assert_eq!(steam_app_id_from_cmdline(&cmdline), Some(1_245_620));
        assert_eq!(steam_app_id_from_cmdline(&["reaper", "AppId=1"]), None);
        assert_eq!(steam_app_id_from_cmdline(&["reaper", "SteamLaunch"]), None);
        assert_eq!(
            steam_app_id_from_cmdline(&["reaper", "SteamLaunch", "--", "AppId=1"]),
            None
        );
        assert_eq!(steam_app_id("1145360"), Some(1_145_360));
        assert_eq!(steam_app_id("0"), None);
        assert_eq!(steam_app_id("x"), None);
    }
}
