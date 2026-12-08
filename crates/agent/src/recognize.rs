//! Reconnaissance des programmes (T036, research.md R8) : décide une fois par
//! identité si l'agent la suit, et le retient.
//!
//! Le classement lui-même est `tdj_core::classify`. Ce module lui donne ce
//! qu'il demande (fichiers voisins, jeux installés, durée en plein écran, état
//! en base) et écrit le programme reconnu. Un programme sans aucun indice
//! n'est jamais écrit (FR-042).

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use tdj_core::classify::{Candidate, Correction, FULLSCREEN_HINT, Lists, Verdict, classify};
use tdj_core::clock::{Monotonic, Timestamp};
use tdj_core::identity::program_identity;
use tdj_core::launcher::InstalledGame;
use tdj_core::model::{Detection, GameId, ProgramId, ProgramState};
use tdj_core::path::ExePath;
use tdj_core::platform::ProcessInfo;
use tdj_core::tracker::ProgramKey;
use tdj_launchers::LauncherCatalog;
use tdj_store::Store;

/// Les catalogues des launchers sont relus à cette cadence : un jeu installé
/// pendant que l'agent tourne est reconnu sans le relancer.
const CATALOG_REFRESH: Duration = Duration::from_secs(15 * 60);

/// Ce que l'agent a conclu d'une identité de programme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Une ligne `program` existe, jeu ou non reconnu : une session s'ouvre
    /// tant qu'il tourne.
    Track(Tracked),
    /// Écarté (liste d'exclusion, ou « pas un jeu ») : jamais réexaminé.
    Ignore,
    /// Aucun indice pour l'instant (R8, règle 7). Rien n'est écrit ; seul le
    /// plein écran prolongé le fait réexaminer. Ses fichiers voisins ne sont
    /// pas gardés : ils n'ont rien donné, et le dossier d'un programme du
    /// système en compte des milliers.
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracked {
    pub program: ProgramId,
    pub game: Option<GameId>,
    pub detection: Detection,
}

pub struct Recognizer {
    lists: &'static Lists,
    catalogs: Vec<Box<dyn LauncherCatalog>>,
    installed: Vec<InstalledGame>,
    loaded_at: Monotonic,
    cache: HashMap<String, Decision>,
    /// Une ligne a été écrite depuis le dernier `take_wrote`.
    wrote: bool,
}

impl Recognizer {
    pub fn new(catalogs: Vec<Box<dyn LauncherCatalog>>, now: Monotonic) -> Recognizer {
        let mut recognizer = Recognizer {
            lists: Lists::embedded(),
            catalogs,
            installed: Vec::new(),
            loaded_at: now,
            cache: HashMap::new(),
            wrote: false,
        };
        recognizer.load_catalogs();
        recognizer
    }

    /// Relit les catalogues s'ils datent de plus de 15 minutes, et remet les
    /// programmes sans indice à l'examen : un jeu installé depuis peut les
    /// reconnaître.
    pub fn refresh_if_due(&mut self, now: Monotonic) {
        if now.since(self.loaded_at) >= CATALOG_REFRESH {
            self.loaded_at = now;
            self.load_catalogs();
            self.cache
                .retain(|_, decision| *decision != Decision::Pending);
        }
    }

    /// Un catalogue absent ou illisible ne dit rien (FR-032).
    fn load_catalogs(&mut self) {
        self.installed = self
            .catalogs
            .iter()
            .filter_map(|catalog| catalog.installed_games().ok())
            .flatten()
            .collect();
    }

    /// Une ligne a-t-elle été écrite depuis le dernier appel ?
    pub fn take_wrote(&mut self) -> bool {
        std::mem::take(&mut self.wrote)
    }

    pub fn tracked(&self, key: &str) -> Option<&Tracked> {
        match self.cache.get(key) {
            Some(Decision::Track(tracked)) => Some(tracked),
            _ => None,
        }
    }

    /// Clé de suivi du processus, ou `None` s'il n'est pas suivi.
    /// `fullscreen_for` : durée d'affilée du processus en plein écran au
    /// premier plan. `now` date les jeux créés.
    pub fn key_for(
        &mut self,
        store: &mut Store,
        info: &ProcessInfo,
        fullscreen_for: Duration,
        now: Timestamp,
    ) -> Option<ProgramKey> {
        let lists = self.lists;
        let identity = program_identity(info, |key| lists.is_excluded(key));
        let siblings = match self.cache.get(&identity) {
            Some(Decision::Track(_)) => return Some(identity),
            Some(Decision::Ignore) => return None,
            Some(Decision::Pending) if fullscreen_for < FULLSCREEN_HINT => return None,
            Some(Decision::Pending) => Vec::new(),
            None => siblings_of(&info.exe_path),
        };
        match self.examine(store, &identity, info, siblings, fullscreen_for, now) {
            Ok(decision) => {
                let tracked = matches!(decision, Decision::Track(_));
                self.cache.insert(identity.clone(), decision);
                tracked.then_some(identity)
            }
            // Rien n'est retenu : la base sera réessayée au prochain sondage.
            Err(e) => {
                eprintln!("temps-de-jeu : {e}");
                None
            }
        }
    }

    fn examine(
        &mut self,
        store: &mut Store,
        identity: &str,
        info: &ProcessInfo,
        siblings: Vec<String>,
        fullscreen_for: Duration,
        now: Timestamp,
    ) -> tdj_store::Result<Decision> {
        let known = store.program(identity)?;
        let correction = known.as_ref().and_then(|program| match program.state {
            ProgramState::Dismissed => Some(Correction::NotGame),
            ProgramState::Game if program.decided_by_user => Some(Correction::Game),
            _ => None,
        });
        let verdict = classify(
            &Candidate {
                process: info,
                correction,
                siblings: &siblings,
                fullscreen_for,
            },
            &self.installed,
            self.lists,
        );

        if let Some(program) = known {
            // Une ligne existante fait foi : la détection ne la contredit
            // jamais (principe II).
            let detection = if program.decided_by_user {
                Detection::User
            } else if let Verdict::Game(title) = &verdict {
                title.detection()
            } else {
                Detection::Heuristic
            };
            return Ok(match program.state {
                ProgramState::Dismissed => Decision::Ignore,
                ProgramState::Game | ProgramState::Unrecognized => Decision::Track(Tracked {
                    program: program.id,
                    game: program.game_id,
                    detection,
                }),
            });
        }

        let name = display_name(&info.exe_path, identity);
        let (game, detection) = match verdict {
            Verdict::Game(title) => (
                Some(store.game_for_title(&title, now.0)?),
                title.detection(),
            ),
            Verdict::Unrecognized { .. } => (None, Detection::Heuristic),
            Verdict::Excluded | Verdict::UserNotGame => return Ok(Decision::Ignore),
            // Sans ligne en base, aucune correction n'a pu être donnée.
            Verdict::Unknown | Verdict::UserGame => return Ok(Decision::Pending),
        };
        let program = store.find_or_create_program(identity, &name, game)?;
        self.wrote = true;
        Ok(Decision::Track(Tracked {
            program: program.id,
            game: program.game_id,
            detection,
        }))
    }
}

/// Nom donné au programme à son enregistrement : l'exécutable sans son
/// extension, casse gardée ; le paquet sans `.app` sous macOS.
fn display_name(exe: &Path, identity: &str) -> String {
    let text = exe.to_string_lossy();
    let key = ExePath::parse(&text).key().to_owned();
    let stem = match key.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => &key,
    };
    if stem.is_empty() {
        identity.to_owned()
    } else {
        stem.to_owned()
    }
}

/// Noms des fichiers voisins de l'exécutable, et ceux de `Contents/Frameworks`
/// d'un paquet `.app` : ce que `classify` regarde pour les indices de jeu. Un
/// dossier illisible n'a pas de voisins.
fn siblings_of(exe: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut read = |dir: &Path| {
        if let Ok(entries) = std::fs::read_dir(dir) {
            names.extend(
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned()),
            );
        }
    };
    if let Some(dir) = exe.parent() {
        read(dir);
    }
    let bundle = exe
        .ancestors()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
        .last();
    if let Some(bundle) = bundle {
        read(&bundle.join("Contents/Frameworks"));
    }
    names
}

#[cfg(test)]
mod tests;
