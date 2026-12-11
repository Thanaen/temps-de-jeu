//! Reconnaissance des programmes (T036, research.md R8) : décide une fois par
//! identité si l'agent la suit, et le retient.
//!
//! Le classement lui-même est `tdj_core::classify`. Ce module lui donne ce
//! qu'il demande (fichiers voisins, jeux installés, durée en plein écran, état
//! en base) et écrit le programme reconnu. Un programme sans aucun indice
//! n'est jamais écrit (FR-042).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use tdj_core::classify::{Candidate, Correction, FULLSCREEN_HINT, Lists, Verdict, classify};
use tdj_core::clock::{Monotonic, Timestamp};
use tdj_core::identity::program_identity;
use tdj_core::launcher::InstalledGame;
use tdj_core::model::{Detection, GameId, Launcher, ProgramId, ProgramState};
use tdj_core::path::ExePath;
use tdj_core::platform::ProcessInfo;
use tdj_core::tracker::ProgramKey;
use tdj_launchers::LauncherCatalog;
use tdj_store::Store;

use crate::report;

/// Les catalogues des launchers sont relus à cette cadence : un jeu installé
/// pendant que l'agent tourne est reconnu sans le relancer.
const CATALOG_REFRESH: Duration = Duration::from_secs(15 * 60);
/// Un jeu Steam que les catalogues ne connaissent pas encore (installé depuis
/// moins de 15 minutes) les fait relire, au plus à cette cadence.
const CATALOG_RELOAD_MIN: Duration = Duration::from_secs(60);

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
    /// Identités à réexaminer au prochain passage, depuis une relecture des
    /// catalogues. Leur ancienne décision sert jusque-là : une session
    /// ouverte garde son programme.
    stale: HashSet<String>,
    /// Clé de suivi de chaque jeu qui tourne : celle du premier de ses
    /// programmes vu. Les autres la prennent aussi, pour qu'un jeu n'ait
    /// qu'une session même quand plusieurs de ses exécutables tournent
    /// (FR-003).
    shared: HashMap<GameId, ProgramKey>,
}

impl Recognizer {
    pub fn new(catalogs: Vec<Box<dyn LauncherCatalog>>, now: Monotonic) -> Recognizer {
        let mut recognizer = Recognizer {
            lists: Lists::embedded(),
            catalogs,
            installed: Vec::new(),
            loaded_at: now,
            cache: HashMap::new(),
            stale: HashSet::new(),
            shared: HashMap::new(),
        };
        recognizer.reload(now);
        recognizer
    }

    /// Relit les catalogues s'ils datent de plus de 15 minutes.
    pub fn refresh_if_due(&mut self, now: Monotonic) {
        if now.since(self.loaded_at) >= CATALOG_REFRESH {
            self.reload(now);
        }
    }

    /// Relit les catalogues et remet à l'examen les programmes que ce qui
    /// s'est installé depuis peut faire reconnaître : ceux sans indice, et
    /// les non reconnus que l'utilisateur n'a pas tranchés.
    fn reload(&mut self, now: Monotonic) {
        self.loaded_at = now;
        // Un catalogue absent ou illisible ne dit rien (FR-032).
        self.installed = self
            .catalogs
            .iter()
            .filter_map(|catalog| catalog.installed_games().ok())
            .flatten()
            .collect();
        self.cache
            .retain(|_, decision| *decision != Decision::Pending);
        self.stale.extend(
            self.cache
                .iter()
                .filter(|(_, decision)| {
                    matches!(decision, Decision::Track(t)
                        if t.game.is_none() && t.detection != Detection::User)
                })
                .map(|(identity, _)| identity.clone()),
        );
    }

    fn knows_steam_app(&self, app_id: u32) -> bool {
        self.installed
            .iter()
            .any(|game| game.launcher == Launcher::Steam && game.external_id == app_id.to_string())
    }

    pub fn tracked(&self, key: &str) -> Option<&Tracked> {
        match self.cache.get(key) {
            Some(Decision::Track(tracked)) => Some(tracked),
            _ => None,
        }
    }

    /// Clé de suivi du processus, ou `None` s'il n'est pas suivi : celle de
    /// son jeu quand un autre programme du même jeu tourne déjà, sinon son
    /// identité. `fullscreen_for` : durée d'affilée du processus en plein
    /// écran au premier plan. `wall` date les jeux créés ; `mono` cadence la
    /// relecture des catalogues.
    pub fn key_for(
        &mut self,
        store: &mut Store,
        info: &ProcessInfo,
        fullscreen_for: Duration,
        wall: Timestamp,
        mono: Monotonic,
    ) -> Option<ProgramKey> {
        let identity = self.identity_for(store, info, fullscreen_for, wall, mono)?;
        match self.tracked(&identity).and_then(|tracked| tracked.game) {
            Some(game) => Some(self.shared.entry(game).or_insert(identity).clone()),
            None => Some(identity),
        }
    }

    /// Oublie la clé des jeux qui ne tournent plus : au prochain lancement,
    /// la session prend le programme vu en premier cette fois-là.
    pub fn release<'a>(&mut self, running: impl IntoIterator<Item = &'a ProgramKey>) {
        let running: HashSet<&ProgramKey> = running.into_iter().collect();
        self.shared.retain(|_, key| running.contains(key));
    }

    fn identity_for(
        &mut self,
        store: &mut Store,
        info: &ProcessInfo,
        fullscreen_for: Duration,
        wall: Timestamp,
        mono: Monotonic,
    ) -> Option<ProgramKey> {
        let lists = self.lists;
        let identity = program_identity(info, |key| lists.is_excluded(key));
        let stale = self.stale.contains(&identity);
        let cached = self.cache.get(&identity);
        let tracked = matches!(cached, Some(Decision::Track(_)));
        // Un jeu Steam installé depuis la dernière lecture manque aux
        // catalogues : ils sont relus, au plus une fois par minute, tant que
        // le programme n'est pas suivi.
        let reload = !tracked
            && info
                .steam_app_id
                .is_some_and(|id| !self.knows_steam_app(id))
            && mono.since(self.loaded_at) >= CATALOG_RELOAD_MIN;
        match cached {
            Some(Decision::Track(_)) if !stale => return Some(identity),
            Some(Decision::Ignore) => return None,
            Some(Decision::Pending) if !stale && !reload && fullscreen_for < FULLSCREEN_HINT => {
                return None;
            }
            _ => {}
        }
        let new = cached.is_none();
        if reload {
            self.reload(mono);
        }
        match self.examine(store, &identity, info, new, fullscreen_for, wall) {
            Ok(decision) => {
                self.stale.remove(&identity);
                let tracked = matches!(decision, Decision::Track(_));
                self.cache.insert(identity.clone(), decision);
                tracked.then_some(identity)
            }
            // La décision d'avant tient, la base sera réessayée au prochain
            // sondage.
            Err(e) => {
                report(e);
                tracked.then_some(identity)
            }
        }
    }

    /// `new` : première fois que l'identité passe ici ; seule elle lit les
    /// fichiers voisins, et seulement si rien d'autre n'a tranché.
    fn examine(
        &mut self,
        store: &mut Store,
        identity: &str,
        info: &ProcessInfo,
        new: bool,
        fullscreen_for: Duration,
        now: Timestamp,
    ) -> tdj_store::Result<Decision> {
        let known = store.program(identity)?;
        let correction = known.as_ref().and_then(|program| match program.state {
            ProgramState::Dismissed => Some(Correction::NotGame),
            ProgramState::Game if program.decided_by_user => Some(Correction::Game),
            _ => None,
        });
        let classify_with = |siblings: &[String]| {
            classify(
                &Candidate {
                    process: info,
                    correction,
                    siblings,
                    fullscreen_for,
                },
                &self.installed,
                self.lists,
            )
        };
        let mut verdict = classify_with(&[]);
        if new && known.is_none() && verdict == Verdict::Unknown {
            verdict = classify_with(&siblings_of(&info.exe_path));
        }

        if let Some(program) = known {
            // Une ligne existante fait foi : la détection ne la contredit
            // jamais (principe II). Seul un non reconnu que personne n'a
            // tranché devient un jeu quand un catalogue le connaît.
            let title = match &verdict {
                Verdict::Game(title) => Some(title),
                _ => None,
            };
            let mut game = program.game_id;
            if program.state == ProgramState::Unrecognized
                && !program.decided_by_user
                && let Some(title) = title
            {
                let id = store.game_for_title(title, now.0)?;
                if store.promote_to_game(program.id, id)? {
                    game = Some(id);
                }
            }
            let detection = match (program.decided_by_user, title) {
                (true, _) => Detection::User,
                (false, Some(title)) => title.detection(),
                (false, None) => Detection::Heuristic,
            };
            return Ok(match program.state {
                ProgramState::Dismissed => Decision::Ignore,
                ProgramState::Game | ProgramState::Unrecognized => Decision::Track(Tracked {
                    program: program.id,
                    game,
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
