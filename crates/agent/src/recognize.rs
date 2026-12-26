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
/// Un programme peut-être installé depuis leur dernière lecture fait relire
/// les catalogues plus tôt, au plus à cette cadence.
const CATALOG_RELOAD_MIN: Duration = Duration::from_secs(60);

/// Ce que l'agent a conclu d'une identité de programme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Une ligne `program` existe, jeu ou non reconnu : une session s'ouvre
    /// tant qu'il tourne.
    Track(Tracked),
    /// Écarté (liste d'exclusion, ou « pas un jeu ») : réexaminé seulement
    /// après une correction (`forget`).
    Ignore,
    /// Aucun indice pour l'instant (R8, règle 7). Rien n'est écrit ; le
    /// plein écran prolongé ou une relecture des catalogues le fait
    /// réexaminer, sans relire ses fichiers voisins : ils n'ont rien donné,
    /// et le dossier d'un programme du système en compte des milliers.
    Pending,
}

impl Decision {
    /// Un catalogue peut encore en faire un jeu : aucun ne le connaît, et
    /// l'utilisateur n'a pas tranché.
    fn is_open(&self) -> bool {
        match self {
            Decision::Pending => true,
            Decision::Track(t) => t.game.is_none() && t.detection != Detection::User,
            Decision::Ignore => false,
        }
    }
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
    /// Un programme peut-être installé depuis la dernière lecture des
    /// catalogues est apparu : ils sont à relire sans attendre l'échéance.
    newcomer: bool,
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
            newcomer: false,
        };
        recognizer.reload(now);
        recognizer
    }

    /// Relit les catalogues s'ils datent de plus de 15 minutes, ou d'une
    /// minute quand un programme peut-être installé depuis est apparu.
    pub fn refresh_if_due(&mut self, now: Monotonic) {
        let due = if self.newcomer {
            CATALOG_RELOAD_MIN
        } else {
            CATALOG_REFRESH
        };
        if now.since(self.loaded_at) >= due {
            self.reload(now);
        }
    }

    /// Relit les catalogues et remet à l'examen les programmes que ce qui
    /// s'est installé depuis peut faire reconnaître : ceux sans indice, et
    /// les non reconnus que l'utilisateur n'a pas tranchés.
    fn reload(&mut self, now: Monotonic) {
        self.loaded_at = now;
        self.newcomer = false;
        // Un catalogue absent ou illisible ne dit rien (FR-032).
        self.installed = self
            .catalogs
            .iter()
            .filter_map(|catalog| catalog.installed_games().ok())
            .flatten()
            .collect();
        // Un programme en attente encore à réexaminer depuis la relecture
        // d'avant n'a pas tourné depuis : il sort du cache, qui ne garde que
        // les programmes récents.
        let stale = &self.stale;
        self.cache.retain(|identity, decision| {
            !(*decision == Decision::Pending && stale.contains(identity))
        });
        let cache = &self.cache;
        self.stale.retain(|identity| cache.contains_key(identity));
        // Les autres restent, marqués à réexaminer, sans relire leurs voisins.
        self.stale.extend(
            self.cache
                .iter()
                .filter(|(_, decision)| decision.is_open())
                .map(|(identity, _)| identity.clone()),
        );
    }

    fn knows_steam_app(&self, app_id: u32) -> bool {
        self.installed
            .iter()
            .any(|game| game.launcher == Launcher::Steam && game.external_id == app_id.to_string())
    }

    /// Oublie la décision prise pour `identity` : une correction l'a
    /// changée en base, le prochain passage la relit.
    pub fn forget(&mut self, identity: &str) {
        self.cache.remove(identity);
        self.stale.remove(identity);
    }

    /// Oublie toutes les décisions : la base a été vidée (FR-026).
    pub fn forget_all(&mut self) {
        self.cache.clear();
        self.stale.clear();
    }

    pub fn tracked(&self, key: &str) -> Option<&Tracked> {
        match self.cache.get(key) {
            Some(Decision::Track(tracked)) => Some(tracked),
            _ => None,
        }
    }

    /// Clé de suivi du processus, ou `None` s'il n'est pas suivi.
    /// `fullscreen_for` : durée d'affilée du processus en plein écran au
    /// premier plan. `wall` date les jeux créés ; `mono` cadence la relecture
    /// des catalogues.
    pub fn key_for(
        &mut self,
        store: &mut Store,
        info: &ProcessInfo,
        fullscreen_for: Duration,
        wall: Timestamp,
        mono: Monotonic,
    ) -> Option<ProgramKey> {
        let lists = self.lists;
        let identity = program_identity(info, |path| lists.excludes(path));
        let stale = self.stale.contains(&identity);
        let cached = self.cache.get(&identity);
        let tracked = matches!(cached, Some(Decision::Track(_)));
        // Un jeu Steam installé depuis la dernière lecture manque aux
        // catalogues : ils sont relus, au plus une fois par minute, tant que
        // le programme n'est pas suivi. Seul Linux donne cet identifiant ;
        // ailleurs, `newcomer` les fait relire.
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
                let was_tracked = tracked;
                let tracked = matches!(decision, Decision::Track(_));
                // Sans indice de jeu, seul un programme d'une bibliothèque
                // Steam compte : le système en lance trop d'autres.
                let appeared =
                    (tracked && !was_tracked) || (new && in_steam_library(&info.exe_path));
                if appeared && decision.is_open() && self.loaded_at < mono {
                    self.newcomer = true;
                }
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
            // Une ligne existante fait foi, sauf devant les listes
            // d'exclusion quand l'utilisateur ne l'a pas tranchée (le
            // principe II ne protège que ses décisions). Seul un non reconnu
            // que personne n'a tranché devient un jeu quand un catalogue le
            // connaît.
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
                // Un programme proposé de nouveau que les listes excluent
                // depuis n'est plus jamais un jeu : il ne se propose pas.
                ProgramState::Unrecognized if verdict == Verdict::Excluded => Decision::Ignore,
                // Rangé dans un jeu sans l'utilisateur, il n'est plus suivi
                // une fois exclu par son nom ou par le dossier de Windows.
                // Java n'est pas concerné : rangé dans un jeu, il le garde
                // même quand le dossier de ce jeu n'est plus lu.
                ProgramState::Game
                    if !program.decided_by_user
                        && self.lists.excludes(&info.exe_path.to_string_lossy()) =>
                {
                    Decision::Ignore
                }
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

/// L'exécutable est-il dans le dossier des jeux d'une bibliothèque Steam ?
fn in_steam_library(exe: &Path) -> bool {
    let text = exe.to_string_lossy();
    ExePath::parse(&text).parts().windows(2).any(|pair| {
        pair[0].eq_ignore_ascii_case("steamapps") && pair[1].eq_ignore_ascii_case("common")
    })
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
