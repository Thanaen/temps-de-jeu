//! Classement d'un programme (T021, research.md R8) : jeu, non reconnu,
//! écarté ou ignoré.
//!
//! Une fonction pure : l'agent lui donne ce qu'il sait du processus (chemin,
//! identifiant Steam, Wine, fichiers voisins, durée en plein écran), la
//! correction de l'utilisateur s'il y en a une, et les jeux installés que
//! les launchers déclarent. Les règles s'appliquent dans l'ordre de R8 et la
//! première qui conclut l'emporte.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Deserialize;

use crate::identity::Title;
use crate::launcher::InstalledGame;
use crate::model::{Launcher, ProgramState, SourceKind};
use crate::path::ExePath;
use crate::platform::ProcessInfo;

/// Plein écran au premier plan au-delà duquel un programme inconnu devient
/// « non reconnu » (R8, règle 6).
pub const FULLSCREEN_HINT: Duration = Duration::from_secs(2 * 60);

/// Correction de l'utilisateur pour ce programme (`program.decided_by_user`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Correction {
    /// « C'est un jeu » : le programme est déjà rattaché à son jeu.
    Game,
    /// « Pas un jeu » : on ne le suit plus, on garde son nom (FR-042).
    NotGame,
}

/// Ce qu'on sait d'un processus au moment de le classer.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub process: &'a ProcessInfo,
    pub correction: Option<Correction>,
    /// Noms des fichiers et dossiers voisins de l'exécutable (et, pour un
    /// paquet macOS, de `Contents/Frameworks`). Seul le système de fichiers
    /// autour de l'exécutable est regardé, jamais le processus (principe IV).
    pub siblings: &'a [String],
    /// Temps passé d'affilée en plein écran au premier plan.
    pub fullscreen_for: Duration,
}

/// Indice qui rend un programme inconnu « non reconnu » (R8, règle 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    Unity,
    Unreal,
    Godot,
    SteamApi,
    Wine,
    Fullscreen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Règle 1 : l'utilisateur a dit « c'est un jeu ».
    UserGame,
    /// Règle 1 : l'utilisateur a dit « pas un jeu ».
    UserNotGame,
    /// Règles 2 à 4. La règle de détection se lit sur `Title::detection`.
    Game(Title),
    /// Règle 6 : suivi à part, hors des stats, jusqu'à ce que l'utilisateur
    /// tranche (FR-008).
    Unrecognized { hint: Hint },
    /// Règle 5 : jamais un jeu, même en plein écran (FR-004).
    Excluded,
    /// Règle 7 : aucun indice pour l'instant. Seul ce cas peut changer avec
    /// le temps passé en plein écran.
    Unknown,
}

impl Verdict {
    /// État du programme à enregistrer ; `None` : rien n'est gardé (FR-042).
    pub fn program_state(&self) -> Option<ProgramState> {
        match self {
            Verdict::UserGame | Verdict::Game(_) => Some(ProgramState::Game),
            Verdict::Unrecognized { .. } => Some(ProgramState::Unrecognized),
            Verdict::UserNotGame => Some(ProgramState::Dismissed),
            Verdict::Excluded | Verdict::Unknown => None,
        }
    }

    /// Le programme est-il suivi (une session s'ouvre pendant qu'il tourne) ?
    pub fn is_tracked(&self) -> bool {
        matches!(
            self.program_state(),
            Some(ProgramState::Game | ProgramState::Unrecognized)
        )
    }
}

/// Ce que les listes embarquées disent d'un exécutable.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Listed {
    /// Catalogue de jeux connus (règle 3) : identifiant stable et nom.
    Game { id: String, name: String },
    /// Émulateur (règle 4).
    Emulator { id: String, name: String },
    /// Exclusion (règle 5).
    Excluded,
    /// Machine virtuelle (Java) : exclue, sauf quand la règle 2 la rattache
    /// à un jeu installé.
    Runtime,
}

/// Listes embarquées (`crates/core/data/`) : catalogue de jeux connus,
/// émulateurs, exclusions, réunis par exécutable. Clés : nom d'exécutable en
/// minuscules, ou paquet `.app` sous macOS. Un exécutable n'est que dans une
/// liste : `parse` refuse les recouvrements.
#[derive(Debug, Clone)]
pub struct Lists(BTreeMap<String, Listed>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    game: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Emulators {
    emulator: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    executables: Vec<String>,
}

impl Lists {
    /// Les listes compilées dans l'app.
    pub fn embedded() -> &'static Lists {
        static LISTS: OnceLock<Lists> = OnceLock::new();
        LISTS.get_or_init(|| {
            Lists::parse(
                include_str!("../data/catalog.toml"),
                include_str!("../data/emulators.toml"),
                include_str!("../data/exclusions.toml"),
            )
            .expect("listes embarquées valides (testé)")
        })
    }

    fn parse(catalog: &str, emulators: &str, exclusions: &str) -> Result<Lists, String> {
        let catalog: Catalog = toml::from_str(catalog).map_err(|e| e.to_string())?;
        let emulators: Emulators = toml::from_str(emulators).map_err(|e| e.to_string())?;
        let exclusions: BTreeMap<String, Vec<String>> =
            toml::from_str(exclusions).map_err(|e| e.to_string())?;

        let mut map = BTreeMap::new();
        let mut insert = |exe: String, listed: Listed| -> Result<(), String> {
            let key = exe.to_lowercase();
            match map.get(&key) {
                Some(other) if *other != listed => Err(format!("{exe} : {other:?} et {listed:?}")),
                _ => {
                    map.insert(key, listed);
                    Ok(())
                }
            }
        };
        for entry in catalog.game {
            for exe in entry.executables {
                let (id, name) = (entry.id.clone(), entry.name.clone());
                insert(exe, Listed::Game { id, name })?;
            }
        }
        for entry in emulators.emulator {
            for exe in entry.executables {
                let (id, name) = (entry.id.clone(), entry.name.clone());
                insert(exe, Listed::Emulator { id, name })?;
            }
        }
        for (group, exes) in exclusions {
            let listed = if group == "runtime" {
                Listed::Runtime
            } else {
                Listed::Excluded
            };
            for exe in exes {
                insert(exe, listed.clone())?;
            }
        }
        Ok(Lists(map))
    }

    fn get(&self, key: &str) -> Option<&Listed> {
        self.0.get(&key.to_lowercase())
    }

    /// L'exécutable (nom de fichier ou paquet `.app`) est-il exclu, même
    /// sous le dossier d'un jeu ?
    pub fn is_excluded(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Listed::Excluded))
    }

    /// L'exécutable est-il une machine virtuelle (Java), exclue sauf sous le
    /// dossier d'un jeu installé ?
    pub fn is_runtime(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Listed::Runtime))
    }

    /// Le programme à ce chemin est-il exclu (règle 5) : par son nom, ou
    /// parce qu'il vit dans le dossier de Windows ?
    pub fn excludes(&self, path: &str) -> bool {
        self.excludes_exe(&ExePath::parse(path))
    }

    fn excludes_exe(&self, exe: &ExePath<'_>) -> bool {
        self.is_excluded(exe.key()) || in_windows_dir(exe)
    }
}

/// Programme du système Windows (`C:\Windows\…`, écran de verrouillage
/// compris), ou de son équivalent dans un préfixe Wine (`drive_c/windows`).
/// Aucun jeu ne s'y installe.
fn in_windows_dir(exe: &ExePath<'_>) -> bool {
    let is_windows_dir = |part: &str| part.eq_ignore_ascii_case("windows");
    match exe.parts() {
        [drive, dir, _, ..] if drive.len() == 2 && drive.ends_with(':') && is_windows_dir(dir) => {
            true
        }
        parts => parts
            .windows(2)
            .any(|pair| pair[0].eq_ignore_ascii_case("drive_c") && is_windows_dir(pair[1])),
    }
}

/// Classe un programme selon les règles de R8, dans l'ordre.
pub fn classify(candidate: &Candidate<'_>, installed: &[InstalledGame], lists: &Lists) -> Verdict {
    // 1. La correction de l'utilisateur l'emporte toujours (principe II).
    match candidate.correction {
        Some(Correction::Game) => return Verdict::UserGame,
        Some(Correction::NotGame) => return Verdict::UserNotGame,
        None => {}
    }

    let path = candidate.process.exe_path.to_string_lossy();
    let exe = ExePath::parse(&path);
    if exe.is_empty() {
        return Verdict::Unknown;
    }
    let listed = lists.get(exe.key());

    // 5, vérifiée avant la règle 2 : un non-jeu installé par un launcher (OBS
    // ou Blender sur Steam, Battle.net dans le préfixe Wine d'un jeu) ou un
    // outil qui porte l'identifiant Steam d'un jeu (Proton) reste un non-jeu
    // (FR-004). Les listes ne se recouvrent pas : cela ne retire rien aux
    // règles 3 et 4.
    if lists.excludes_exe(&exe) {
        return Verdict::Excluded;
    }

    // 2. Jeu installé par un launcher : exécutable déclaré, sinon le dossier
    // d'installation le plus précis qui le contient, sinon identifiant Steam
    // (Proton compris, FR-057).
    if let Some(game) = owner(installed, &exe) {
        return Verdict::Game(launcher_title(game));
    }
    if let Some(app_id) = candidate.process.steam_app_id {
        let app_id = app_id.to_string();
        if let Some(game) = installed
            .iter()
            .find(|game| game.launcher == Launcher::Steam && game.external_id == app_id)
        {
            return Verdict::Game(launcher_title(game));
        }
    }

    match listed {
        // 3. Catalogue embarqué de jeux connus.
        Some(Listed::Game { id, name }) => {
            return Verdict::Game(Title {
                name: name.clone(),
                source: SourceKind::Catalog,
                external_id: id.clone(),
            });
        }
        // 4. Émulateur : compté sous son propre nom (FR-057).
        Some(Listed::Emulator { id, name }) => {
            return Verdict::Game(Title {
                name: name.clone(),
                source: SourceKind::Emulator,
                external_id: id.clone(),
            });
        }
        Some(Listed::Runtime) => return Verdict::Excluded,
        Some(Listed::Excluded) | None => {}
    }

    // 6. Indices de jeu : non reconnu (FR-008).
    if let Some(hint) = hint(candidate, &exe) {
        return Verdict::Unrecognized { hint };
    }

    // 7. Sinon, ignoré.
    Verdict::Unknown
}

fn launcher_title(game: &InstalledGame) -> Title {
    Title {
        name: game.name.clone(),
        source: SourceKind::Launcher(game.launcher),
        external_id: game.external_id.clone(),
    }
}

/// Le jeu installé auquel appartient l'exécutable : celui qui le déclare,
/// sinon celui dont le dossier d'installation le contient au plus près (un
/// préfixe Wine qui en contient un autre ne l'emporte pas sur lui). Entre
/// deux launchers qui déclarent le même dossier, le premier de la liste
/// l'emporte (`tdj_launchers::system_catalogs` en fixe l'ordre).
fn owner<'g>(installed: &'g [InstalledGame], exe: &ExePath<'_>) -> Option<&'g InstalledGame> {
    let declared = installed.iter().find(|game| {
        game.executables.iter().any(|known| {
            let known = known.to_string_lossy();
            exe.same_as(&ExePath::parse(&known))
        })
    });
    declared.or_else(|| {
        installed
            .iter()
            .filter_map(|game| {
                game.install_dirs
                    .iter()
                    .filter_map(|dir| {
                        let dir = dir.to_string_lossy();
                        let dir = ExePath::parse(&dir);
                        exe.is_under(&dir).then_some(dir.parts().len())
                    })
                    .max()
                    .map(|depth| (depth, game))
            })
            .min_by_key(|(depth, _)| Reverse(*depth))
            .map(|(_, game)| game)
    })
}

fn hint(candidate: &Candidate<'_>, exe: &ExePath<'_>) -> Option<Hint> {
    let stem = exe.stem();
    let siblings: Vec<String> = candidate
        .siblings
        .iter()
        .map(|s| s.to_lowercase())
        .collect();
    let has = |name: &str| siblings.iter().any(|s| s == name);

    if has("unityplayer.dll")
        || has("unityplayer.so")
        || has("unityplayer.dylib")
        || (!stem.is_empty() && has(&format!("{stem}_data")))
    {
        return Some(Hint::Unity);
    }
    let unreal_binaries = exe.parts().windows(2).any(|pair| {
        pair[0].eq_ignore_ascii_case("Binaries")
            && ["Win64", "Linux", "Mac"]
                .iter()
                .any(|os| pair[1].eq_ignore_ascii_case(os))
    });
    if unreal_binaries || stem.ends_with("-shipping") {
        return Some(Hint::Unreal);
    }
    if siblings.iter().any(|s| s.ends_with(".pck")) {
        return Some(Hint::Godot);
    }
    if [
        "steam_api64.dll",
        "steam_api.dll",
        "libsteam_api.so",
        "libsteam_api.dylib",
    ]
    .into_iter()
    .any(has)
    {
        return Some(Hint::SteamApi);
    }
    if candidate.process.runs_under_wine {
        return Some(Hint::Wine);
    }
    if candidate.fullscreen_for >= FULLSCREEN_HINT {
        return Some(Hint::Fullscreen);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_lists_are_refused() {
        let catalog = "[[game]]\nid = \"a\"\nname = \"A\"\nexecutables = [\"a.exe\"]\n";
        let emulators = "[[emulator]]\nid = \"b\"\nname = \"B\"\nexecutables = [\"b.exe\"]\n";
        assert!(Lists::parse(catalog, emulators, "other = [\"c.exe\"]").is_ok());
        assert!(Lists::parse(catalog, emulators, "other = [\"A.EXE\"]").is_err());
        let twice = "[[emulator]]\nid = \"b\"\nname = \"B\"\nexecutables = [\"a.exe\"]\n";
        assert!(Lists::parse(catalog, twice, "").is_err());
        // Une table mal nommée n'est pas lue en silence.
        assert!(Lists::parse(emulators, emulators, "").is_err());
    }

    #[test]
    fn embedded_lists_parse() {
        let lists = Lists::embedded();
        assert!(lists.is_excluded("CHROME.EXE"));
        assert!(!lists.is_excluded("hades.exe"));
    }
}
