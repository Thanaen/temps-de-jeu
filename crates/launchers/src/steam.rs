//! Catalogue Steam (T025, research.md R7) : Windows, macOS et Linux, Proton
//! compris (FR-002, FR-057).
//!
//! - Bibliothèques : `steamapps/libraryfolders.vdf` à la racine de Steam
//!   (ancien emplacement : `config/libraryfolders.vdf`).
//! - Jeux installés : `appmanifest_<appid>.acf` de chaque bibliothèque, jeu
//!   dans `steamapps/common/<installdir>`.
//! - Temps déjà joué : `userdata/<compte>/config/localconfig.vdf` du compte
//!   utilisé en dernier (`config/loginusers.vdf`), en minutes.
//!
//! L'identifiant Steam d'un processus en cours (`SteamAppId`, `reaper`) se
//! lit côté plateforme : voir `tdj_core::launcher`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keyvalues_parser::{Obj, Value};
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::registry::{Registry, SystemRegistry};
use crate::vdf::{self, get_str};
use crate::{CatalogError, LauncherCatalog, installer_path};

/// Steam, lu depuis une ou plusieurs racines d'installation.
#[derive(Debug, Clone)]
pub struct Steam {
    roots: Vec<PathBuf>,
}

impl Steam {
    /// Steam installé aux racines données (tests, réglage avancé).
    pub fn new(roots: Vec<PathBuf>) -> Steam {
        Steam { roots }
    }

    /// Les emplacements de Steam sur ce système. Sous Windows, le dossier
    /// choisi à l'installation (`SteamPath` dans le registre), puis les deux
    /// dossiers par défaut.
    pub fn system() -> Steam {
        let mut roots = Vec::new();
        if cfg!(windows) {
            roots.extend(registered_root(&SystemRegistry));
            roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
            roots.push(PathBuf::from(r"C:\Program Files\Steam"));
        } else {
            roots.extend(dirs::data_dir().map(|d| d.join("Steam")));
        }
        if cfg!(all(unix, not(target_os = "macos")))
            && let Some(home) = dirs::home_dir()
        {
            roots.push(home.join(".steam/steam"));
            roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
            roots.push(home.join("snap/steam/common/.local/share/Steam"));
        }
        Steam { roots }
    }

    fn existing_roots(&self) -> impl Iterator<Item = &PathBuf> {
        self.roots
            .iter()
            .filter(|root| root.join("steamapps").is_dir())
    }
}

/// Le dossier choisi à l'installation de Steam sous Windows, que Steam
/// écrit en minuscules avec des `/`.
pub fn registered_root(registry: &dyn Registry) -> Option<PathBuf> {
    registry
        .string(r"HKCU\Software\Valve\Steam", "SteamPath")
        .and_then(|path| installer_path(&path))
}

impl LauncherCatalog for Steam {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    /// Un même jeu vu deux fois (deux racines qui sont la même installation,
    /// `~/.steam/steam` lien vers `~/.local/share/Steam`) n'est rendu qu'une
    /// fois, avec le premier chemin trouvé.
    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let libraries: Vec<PathBuf> = self.existing_roots().flat_map(|r| libraries(r)).collect();
        if libraries.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        let mut games = Vec::new();
        let mut ids = BTreeSet::new();
        for library in libraries {
            let steamapps = library.join("steamapps");
            // Disque débranché, bibliothèque supprimée : on passe.
            let Ok(entries) = std::fs::read_dir(&steamapps) else {
                continue;
            };
            let mut manifests: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| is_manifest(path))
                .collect();
            manifests.sort();
            for path in manifests {
                // Un manifeste illisible ne cache pas les autres jeux.
                let Some(game) = vdf::read(&path)
                    .ok()
                    .and_then(|state| installed_game(&steamapps, &state))
                else {
                    continue;
                };
                if ids.insert(game.external_id.clone()) {
                    games.push(game);
                }
            }
        }
        Ok(games)
    }

    /// Temps du compte utilisé en dernier, sur la première racine qui en a
    /// un. Steam y compte aussi des applis qui ne sont pas des jeux (Wallpaper
    /// Engine, SteamVR) : l'import ne garde que les jeux connus.
    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        let mut error = CatalogError::NotInstalled;
        for root in self.existing_roots() {
            match playtime_at(root) {
                Ok(times) => return Ok(times),
                Err(e) => error = e,
            }
        }
        Err(error)
    }
}

/// Bibliothèques d'une racine : celles de `libraryfolders.vdf` d'abord, avec
/// les chemins que Steam y écrit (réels, pas des liens), puis la racine
/// elle-même, qui reste lue si le fichier est absent ou abîmé.
fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut found = [
        root.join("steamapps").join("libraryfolders.vdf"),
        root.join("config").join("libraryfolders.vdf"),
    ]
    .iter()
    .find_map(|file| vdf::read(file).ok())
    .map(|folders| library_paths(&folders))
    .unwrap_or_default();
    found.push(root.to_owned());
    found
}

/// Bibliothèques déclarées dans `libraryfolders.vdf`, ancien format compris.
fn library_paths(folders: &Obj<'_>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for (key, values) in folders.iter() {
        if !key.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        for value in values {
            match value {
                // Format actuel : { "path" "…" … }.
                Value::Obj(folder) => paths.extend(get_str(folder, "path").map(PathBuf::from)),
                // Ancien format : "1" "D:\\SteamLibrary".
                Value::Str(path) => paths.push(PathBuf::from(path.as_ref())),
            }
        }
    }
    paths
}

/// Le jeu d'un `appmanifest_<appid>.acf`, s'il est entièrement installé
/// (bit 4 de `StateFlags`) et n'est pas un outil de Steam.
fn installed_game(steamapps: &Path, state: &Obj<'_>) -> Option<InstalledGame> {
    let app_id: u32 = get_str(state, "appid")?.parse().ok()?;
    let name = get_str(state, "name")?;
    let install_dir = get_str(state, "installdir")?;
    let flags: u32 = get_str(state, "StateFlags")?.parse().ok()?;
    if flags & 4 == 0 || is_tool_id(app_id) || is_tool_name(name) {
        return None;
    }
    Some(InstalledGame {
        launcher: Launcher::Steam,
        external_id: app_id.to_string(),
        name: name.to_owned(),
        install_dirs: vec![steamapps.join("common").join(install_dir)],
        executables: Vec::new(),
    })
}

/// Applications de Steam qui ne sont pas des jeux : outils qui font tourner
/// les jeux (contracts/platform.md, catalogues de launchers), et logiciels
/// courants qui compteraient des milliers d'heures à l'import.
fn is_tool_id(app_id: u32) -> bool {
    const TOOL_IDS: [u32; 7] = [
        228_980,   // Steamworks Common Redistributables
        1_070_560, // Steam Linux Runtime 1.0 (scout)
        1_391_110, // Steam Linux Runtime 2.0 (soldier)
        1_628_350, // Steam Linux Runtime 3.0 (sniper)
        1_493_710, // Proton Experimental
        250_820,   // SteamVR
        431_960,   // Wallpaper Engine
    ];
    TOOL_IDS.contains(&app_id)
}

/// Les versions de Proton et du runtime changent d'identifiant ; leur nom
/// garde le même début. « Proton » seul ne suffit pas : des jeux commencent
/// ainsi (Proton Pulse).
fn is_tool_name(name: &str) -> bool {
    [
        "Proton Experimental",
        "Proton Hotfix",
        "Proton Next",
        "Proton EasyAntiCheat",
        "Proton BattlEye",
        "Proton Voice Files",
        "Steam Linux Runtime",
        "Steamworks ",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
        || name
            .strip_prefix("Proton ")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn playtime_at(root: &Path) -> Result<Vec<PriorPlaytime>, CatalogError> {
    let users = root.join("config").join("loginusers.vdf");
    let account = most_recent_account(&vdf::read(&users)?).ok_or_else(|| CatalogError::Format {
        path: users.clone(),
        message: "aucun compte".into(),
    })?;
    let config = root
        .join("userdata")
        .join(account.to_string())
        .join("config")
        .join("localconfig.vdf");
    let apps = vdf::read_at(&config, &["Software", "Valve", "Steam", "apps"])?;
    Ok(apps.as_ref().map(playtimes).unwrap_or_default())
}

/// Compte utilisé en dernier (`MostRecent`, sinon le plus récent
/// `Timestamp`), en identifiant de compte court : le nom de son dossier dans
/// `userdata`.
fn most_recent_account(users: &Obj<'_>) -> Option<u64> {
    const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;
    users
        .iter()
        .filter_map(|(id, values)| {
            let user = values.first()?.get_obj()?;
            let account = id.parse::<u64>().ok()?.checked_sub(STEAM_ID64_BASE)?;
            let recent = get_str(user, "MostRecent") == Some("1");
            let stamp: u64 = get_str(user, "Timestamp")
                .and_then(|t| t.parse().ok())
                .unwrap_or(0);
            Some(((recent, stamp), account))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, account)| account)
}

/// Temps par appli de `Software/Valve/Steam/apps` dans `localconfig.vdf`
/// (`Playtime`, en minutes), sans les outils ni les temps nuls.
fn playtimes(apps: &Obj<'_>) -> Vec<PriorPlaytime> {
    apps.iter()
        .filter_map(|(id, values)| {
            let app_id: u32 = id.parse().ok()?;
            let app = values.first()?.get_obj()?;
            let minutes: u64 = get_str(app, "Playtime")?.parse().ok()?;
            (minutes > 0 && !is_tool_id(app_id)).then(|| PriorPlaytime {
                launcher: Launcher::Steam,
                external_id: app_id.to_string(),
                total: Duration::from_secs(minutes.saturating_mul(60)),
            })
        })
        .collect()
}

fn is_manifest(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("appmanifest_") && name.ends_with(".acf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Obj<'static> {
        vdf::parse(text).unwrap()
    }

    #[test]
    fn library_folders_in_both_formats() {
        let windows = include_str!("../../../tests/fixtures/steam/windows/libraryfolders.vdf");
        assert_eq!(
            library_paths(&parse(windows)),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary")
            ]
        );
        let linux = include_str!("../../../tests/fixtures/steam/linux/libraryfolders.vdf");
        assert_eq!(
            library_paths(&parse(linux)),
            [
                PathBuf::from("/home/player/.local/share/Steam"),
                PathBuf::from("/mnt/games/SteamLibrary")
            ]
        );
        let legacy = include_str!("../../../tests/fixtures/steam/legacy-libraryfolders.vdf");
        assert_eq!(
            library_paths(&parse(legacy)),
            [
                PathBuf::from(r"D:\SteamLibrary"),
                PathBuf::from(r"E:\Jeux\Steam")
            ]
        );
    }

    #[test]
    fn a_hand_edited_backslash_is_read_as_is() {
        let folders = parse("\"libraryfolders\"\n{\n\t\"1\"\t\"D:\\SteamLibrary\"\n}\n");
        assert_eq!(library_paths(&folders), [PathBuf::from(r"D:\SteamLibrary")]);
    }

    #[test]
    fn manifests_without_the_fields_are_not_games() {
        let state = parse(
            "\"AppState\"\n{\n\t\"appid\"\t\"1\"\n\t\"name\"\t\"x\"\n\t\"StateFlags\"\t\"4\"\n}\n",
        );
        assert_eq!(installed_game(Path::new("steamapps"), &state), None);
    }

    #[test]
    fn software_sold_on_steam_is_not_a_game() {
        let state = parse(
            "\"AppState\"\n{\n\t\"appid\"\t\"431960\"\n\t\"name\"\t\"Wallpaper Engine\"\n\t\"installdir\"\t\"wallpaper_engine\"\n\t\"StateFlags\"\t\"4\"\n}\n",
        );
        assert_eq!(installed_game(Path::new("steamapps"), &state), None);
    }

    #[test]
    fn an_absurd_playtime_does_not_overflow() {
        let apps = parse("\"apps\"\n{\n\"10\"\n{\n\"Playtime\"\t\"18446744073709551615\"\n}\n}\n");
        assert_eq!(playtimes(&apps)[0].total, Duration::from_secs(u64::MAX));
    }
}
