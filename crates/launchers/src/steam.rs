//! Catalogue Steam (T025, research.md R7) : Windows, macOS et Linux, Proton
//! compris (FR-002, FR-057).
//!
//! - Bibliothèques : `steamapps/libraryfolders.vdf` à la racine de Steam
//!   (ancien emplacement : `config/libraryfolders.vdf`).
//! - Jeux installés : `appmanifest_<appid>.acf` de chaque bibliothèque, jeu
//!   dans `steamapps/common/<installdir>`.
//! - Temps déjà joué : `userdata/<compte>/config/localconfig.vdf` du compte
//!   utilisé en dernier (`config/loginusers.vdf`), en minutes.
//! - Identifiant d'un processus : variable `SteamAppId`, ou ligne de
//!   commande du processus parent `reaper SteamLaunch AppId=…` sous Linux.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keyvalues_parser::{Obj, Value};
use tdj_core::model::Launcher;

use crate::vdf::{get_obj, get_str};
use crate::{CatalogError, InstalledGame, LauncherCatalog, PriorPlaytime, vdf};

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

    /// Les emplacements par défaut de Steam sur ce système. Sous Windows, le
    /// chemin choisi à l'installation se lit dans le registre : ce sera fait
    /// avec les autres launchers Windows (lot L07) ; en attendant, les deux
    /// dossiers par défaut.
    pub fn system() -> Steam {
        let mut roots = Vec::new();
        if cfg!(windows) {
            roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
            roots.push(PathBuf::from(r"C:\Program Files\Steam"));
        } else if cfg!(target_os = "macos") {
            roots.extend(dirs::data_dir().map(|d| d.join("Steam")));
        } else {
            roots.extend(dirs::data_dir().map(|d| d.join("Steam")));
            if let Some(home) = dirs::home_dir() {
                roots.push(home.join(".steam/steam"));
                roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
                roots.push(home.join("snap/steam/common/.local/share/Steam"));
            }
        }
        Steam { roots }
    }

    /// Racines qui existent, sans doublon (`~/.steam/steam` est souvent un
    /// lien vers `~/.local/share/Steam`).
    fn existing_roots(&self) -> Vec<PathBuf> {
        let mut seen = BTreeSet::new();
        self.roots
            .iter()
            .filter(|root| root.join("steamapps").is_dir())
            .filter(|root| seen.insert(canonical(root)))
            .cloned()
            .collect()
    }
}

impl LauncherCatalog for Steam {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let roots = self.existing_roots();
        if roots.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        let mut libraries = Vec::new();
        let mut seen = BTreeSet::new();
        for root in &roots {
            let mut found = vec![root.clone()];
            if let Some(file) = library_file(root) {
                let text = read_text(&file)?;
                found.extend(parse_library_folders(&text).map_err(|message| {
                    CatalogError::Format {
                        path: file.clone(),
                        message,
                    }
                })?);
            }
            for library in found {
                if seen.insert(canonical(&library)) {
                    libraries.push(library);
                }
            }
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
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Ok(Some(manifest)) = parse_manifest(&text) else {
                    continue;
                };
                if !ids.insert(manifest.app_id) {
                    continue;
                }
                games.push(InstalledGame {
                    launcher: Launcher::Steam,
                    external_id: manifest.app_id.to_string(),
                    name: manifest.name,
                    install_dirs: vec![steamapps.join("common").join(manifest.install_dir)],
                    executables: Vec::new(),
                });
            }
        }
        Ok(games)
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        let roots = self.existing_roots();
        let root = roots.first().ok_or(CatalogError::NotInstalled)?;
        let users = root.join("config").join("loginusers.vdf");
        let account =
            most_recent_account(&vdf::read(&users)?).ok_or_else(|| CatalogError::Format {
                path: users.clone(),
                message: "aucun compte".into(),
            })?;
        let config = root
            .join("userdata")
            .join(account.to_string())
            .join("config")
            .join("localconfig.vdf");
        Ok(playtimes(&vdf::read(&config)?))
    }
}

/// Un `appmanifest_<appid>.acf` lu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub app_id: u32,
    pub name: String,
    pub install_dir: String,
}

/// Lit un manifeste. `Ok(None)` : pas un jeu installé (téléchargement en
/// cours, ou outil que Steam installe comme une appli : Proton, Steam Linux
/// Runtime, redistribuables).
pub fn parse_manifest(text: &str) -> Result<Option<Manifest>, String> {
    let state = vdf::parse(text)?;
    let field = |key: &str| {
        get_str(&state, key)
            .map(str::to_owned)
            .ok_or_else(|| format!("champ {key} absent"))
    };
    let app_id: u32 = field("appid")?
        .parse()
        .map_err(|_| "appid illisible".to_owned())?;
    let name = field("name")?;
    let install_dir = field("installdir")?;
    // Bit 4 de StateFlags : entièrement installé.
    let installed = get_str(&state, "StateFlags")
        .and_then(|flags| flags.parse::<u32>().ok())
        .is_some_and(|flags| flags & 4 != 0);
    if !installed || is_tool(app_id, &name) {
        return Ok(None);
    }
    Ok(Some(Manifest {
        app_id,
        name,
        install_dir,
    }))
}

/// Applications que Steam installe pour faire tourner les jeux et qui n'en
/// sont pas (contracts/platform.md, catalogues de launchers).
pub fn is_tool(app_id: u32, name: &str) -> bool {
    const TOOL_IDS: [u32; 5] = [
        228_980,   // Steamworks Common Redistributables
        1_070_560, // Steam Linux Runtime 1.0 (scout)
        1_391_110, // Steam Linux Runtime 2.0 (soldier)
        1_628_350, // Steam Linux Runtime 3.0 (sniper)
        1_493_710, // Proton Experimental
    ];
    TOOL_IDS.contains(&app_id)
        || ["Proton ", "Steam Linux Runtime", "Steamworks "]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        || name == "Proton Experimental"
}

/// Bibliothèques déclarées dans `libraryfolders.vdf`, ancien format compris.
pub fn parse_library_folders(text: &str) -> Result<Vec<PathBuf>, String> {
    let root = vdf::parse(text)?;
    let mut paths = Vec::new();
    for (key, values) in root.iter() {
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
    Ok(paths)
}

/// Identifiant Steam d'un jeu d'après la ligne de commande de son processus
/// parent sous Linux : `reaper SteamLaunch AppId=1245620 -- …` (FR-057).
pub fn app_id_from_cmdline<S: AsRef<str>>(args: &[S]) -> Option<u32> {
    let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    let launch = args.iter().position(|arg| *arg == "SteamLaunch")?;
    args[launch + 1..]
        .iter()
        .take_while(|arg| **arg != "--")
        .find_map(|arg| arg.strip_prefix("AppId="))
        .and_then(parse_app_id)
}

/// Identifiant Steam d'après la variable `SteamAppId` d'un processus.
pub fn app_id_from_env(value: Option<&str>) -> Option<u32> {
    value.and_then(parse_app_id)
}

fn parse_app_id(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|id| *id != 0)
}

/// Compte utilisé en dernier (`MostRecent`), en identifiant de compte court
/// (le nom du dossier dans `userdata`).
fn most_recent_account(users: &Obj<'_>) -> Option<u64> {
    const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;
    let mut best: Option<(bool, u64, u64)> = None;
    for (id, values) in users.iter() {
        let Some(user) = values.first().and_then(Value::get_obj) else {
            continue;
        };
        let Some(account) = id
            .parse::<u64>()
            .ok()
            .and_then(|id| id.checked_sub(STEAM_ID64_BASE))
        else {
            continue;
        };
        let recent = get_str(user, "MostRecent") == Some("1");
        let stamp = get_str(user, "Timestamp")
            .and_then(|t| t.parse().ok())
            .unwrap_or(0);
        let candidate = (recent, stamp, account);
        if best.is_none_or(|b| (candidate.0, candidate.1) > (b.0, b.1)) {
            best = Some(candidate);
        }
    }
    best.map(|(_, _, account)| account)
}

/// Temps par appli dans `localconfig.vdf` (`Playtime`, en minutes), sans les
/// outils ni les temps nuls.
fn playtimes(config: &Obj<'_>) -> Vec<PriorPlaytime> {
    let apps = ["Software", "Valve", "Steam", "apps"]
        .iter()
        .try_fold(config, |obj, key| get_obj(obj, key));
    let Some(apps) = apps else {
        return Vec::new();
    };
    apps.iter()
        .filter_map(|(id, values)| {
            let app_id: u32 = id.parse().ok()?;
            let app = values.first()?.get_obj()?;
            let minutes: u64 = get_str(app, "Playtime")?.parse().ok()?;
            (minutes > 0 && !is_tool(app_id, "")).then(|| PriorPlaytime {
                launcher: Launcher::Steam,
                external_id: app_id.to_string(),
                total: Duration::from_secs(minutes * 60),
            })
        })
        .collect()
}

fn library_file(root: &Path) -> Option<PathBuf> {
    [
        root.join("steamapps").join("libraryfolders.vdf"),
        root.join("config").join("libraryfolders.vdf"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

fn is_manifest(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("appmanifest_") && name.ends_with(".acf"))
}

fn read_text(path: &Path) -> Result<String, CatalogError> {
    std::fs::read_to_string(path).map_err(|source| CatalogError::Io {
        path: path.to_owned(),
        source,
    })
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}
