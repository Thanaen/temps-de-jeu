//! Moteur de l'agent (T036) : un sondage après l'autre, des processus du
//! système aux sessions en base et à l'état en direct de l'interface.
//!
//! [`Agent`] ne connaît ni le socket ni les fils : `tick` fait un sondage,
//! `live` décrit l'état, `stop` clôt les sessions. La boucle qui les appelle
//! est dans `lib.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use tdj_core::classify::Lists;
use tdj_core::clock::{Clock, Monotonic, Timestamp};
use tdj_core::model::{GameId, Precision, SessionId};
use tdj_core::platform::{
    ActivitySource, Autostart, AutostartState, Foreground, ForegroundSource, LastInput,
    PowerEvents, ProcessSource,
};
use tdj_core::protocol::{CurrentSession, Live};
use tdj_core::tracker::{Measure, Observation, Probe, ProgramKey, Tracker, TrackerEvent, pids};
use tdj_launchers::LauncherCatalog;
use tdj_store::{GameName, NewSession, SessionProgress, Store};

use crate::friends::{Friends, Playing};
use crate::recognize::Recognizer;
use crate::report;

mod corrections;

/// Clé de `app_state` posée quand l'agent a inscrit le démarrage automatique.
/// Une fois posée, il ne l'inscrit plus que s'il l'est encore : désactivé ou
/// supprimé depuis l'OS, il le reste (FR-016).
const AUTOSTART_KEY: &str = "autostart_registered_at";

/// Ce qu'un sondage a fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    /// Une écriture a touché la base : l'interface relit ce qu'elle affiche.
    pub wrote: bool,
    /// Délai jusqu'au prochain sondage.
    pub next: Duration,
}

/// Une session ouverte en base, et ce que l'agent en sait.
#[derive(Debug)]
struct OpenSession {
    id: SessionId,
    /// `None` pour un programme non reconnu : hors des totaux et de l'accueil.
    game: Option<GameId>,
    started_at: Timestamp,
    local_date: String,
    /// Temps actif du dernier point de contrôle écrit.
    written_active_ms: i64,
    /// Temps actif écrit que le total du jour lu compte déjà : celui du
    /// dernier point de contrôle à la dernière lecture réussie du total.
    counted_active_ms: i64,
    /// Processus de la session au dernier sondage : ceux de tous les
    /// programmes du jeu qui tournent.
    pids: Vec<u32>,
}

/// Début de session que la base n'a pas pu écrire : rejoué avant l'événement
/// suivant de ce programme, pour que la session ne soit pas perdue.
#[derive(Debug)]
struct PendingOpen {
    started_at: Timestamp,
    local_date: String,
    utc_offset_min: i32,
    precision: Precision,
}

pub struct Agent<C, P, F, A, W, S> {
    probe: Probe<C, P, F, A, W>,
    autostart: S,
    tracker: Tracker,
    store: Store,
    recognizer: Recognizer,
    open: BTreeMap<ProgramKey, OpenSession>,
    unopened: BTreeMap<ProgramKey, PendingOpen>,
    /// Clé de suivi de chaque jeu qui tourne, par jeu pour les stats :
    /// l'identité du premier de ses programmes vu. Ses autres programmes la
    /// prennent aussi, ceux des jeux fusionnés dans le sien compris, pour
    /// qu'un jeu n'ait qu'une session quand plusieurs de ses exécutables
    /// tournent (FR-003, FR-025).
    leads: HashMap<GameId, ProgramKey>,
    /// Processus au premier plan en plein écran, et depuis quand (R8, règle 6).
    fullscreen: Option<(u32, Monotonic)>,
    foreground: Foreground,
    degraded: bool,
    /// Jeux en cours, par jeu d'origine : leur nom affiché et leur jeu pour
    /// les stats, ou `None` s'ils n'existent plus ou attendent leur
    /// suppression (FR-026). Un jeu absent n'a pas encore été lu.
    names: HashMap<GameId, Option<GameName>>,
    /// Jeu pour les stats de chaque jeu d'origine déjà lu, qui regroupe les
    /// programmes en cours sous une seule session (FR-003, FR-025). Il
    /// ignore le délai d'annulation d'une suppression, et une lecture ratée
    /// garde la dernière valeur lue.
    grouping: HashMap<GameId, GameId>,
    /// Temps actif écrit du jour, sessions ouvertes comprises.
    today: Option<(String, i64)>,
    /// Ce que `refresh` lit est à relire : une écriture l'a changé, ou une
    /// lecture a échoué. Jusque-là, la dernière valeur lue sert.
    reread: bool,
    unrecognized: u32,
    undos: corrections::Undos,
    /// Prochaine échéance de purge que la base retient.
    next_purge: Option<i64>,
    /// Une correction appliquée depuis le dernier sondage : le suivant dit
    /// aux écrans de relire la base.
    corrected: bool,
}

impl<C, P, F, A, W, S> Agent<C, P, F, A, W, S>
where
    C: Clock,
    P: ProcessSource,
    F: ForegroundSource,
    A: ActivitySource,
    W: PowerEvents,
    S: Autostart,
{
    /// Clôt les sessions restées ouvertes par un arrêt brutal, purge les
    /// échéances passées (FR-007), oublie les non reconnus désormais
    /// exclus et fusionne les sessions d'un jeu qui se chevauchent ou se
    /// suivent de près, puis inscrit le démarrage automatique au premier
    /// lancement (FR-001) et le réécrit tant qu'il est actif, pour
    /// qu'il suive l'app déplacée. Au premier lancement aussi, importe le
    /// temps déjà connu des launchers (FR-032).
    pub fn start(
        probe: Probe<C, P, F, A, W>,
        autostart: S,
        mut store: Store,
        catalogs: Vec<Box<dyn LauncherCatalog>>,
        tz: TimeZone,
    ) -> tdj_store::Result<Agent<C, P, F, A, W, S>> {
        let now = probe.clock.now();
        store.on_agent_start(now.0)?;
        // Un programme qu'une version plus ancienne proposait, et que les
        // listes excluent désormais, n'est plus proposé. Un échec sera
        // retenté au prochain démarrage.
        if let Err(e) = store.forget_excluded(|identity| Lists::embedded().excludes(identity)) {
            report(e);
        }
        // Sessions d'un même jeu qui se chevauchent ou se suivent de près (#110).
        if let Err(e) = store.coalesce_sessions() {
            report(e);
        }
        ensure_autostart(&autostart, &store, now);
        // Un import manqué sera retenté au prochain démarrage.
        if let Err(e) = crate::import::prior_time_once(&mut store, &catalogs, now.0) {
            report(e);
        }
        let recognizer = Recognizer::new(catalogs, probe.clock.monotonic());
        let unrecognized = store.unrecognized_pending()?;
        let next_purge = store.next_purge_at()?;
        Ok(Agent {
            probe,
            autostart,
            tracker: Tracker::new(tz),
            store,
            recognizer,
            open: BTreeMap::new(),
            unopened: BTreeMap::new(),
            leads: HashMap::new(),
            fullscreen: None,
            foreground: Foreground::Other,
            degraded: false,
            names: HashMap::new(),
            grouping: HashMap::new(),
            today: None,
            reread: false,
            unrecognized,
            undos: corrections::Undos::new(now.0),
            next_purge,
            corrected: false,
        })
    }

    /// Un sondage : observe le système, fait avancer le suivi et écrit les
    /// sessions. Une erreur d'écriture est dite et n'arrête rien.
    pub fn tick(&mut self) -> Tick {
        let before = self.store.total_changes();
        let mono = self.probe.clock.monotonic();
        let wall = self.probe.clock.now();
        self.purge_due(wall.0);
        self.recognizer.refresh_if_due(mono);
        let fullscreen = self.fullscreen;
        let (recognizer, store, leads, grouping) = (
            &mut self.recognizer,
            &mut self.store,
            &mut self.leads,
            &mut self.grouping,
        );
        let (observation, events) = self.probe.step(&mut self.tracker, |info| {
            let fullscreen_for = match fullscreen {
                Some((pid, since)) if pid == info.pid => mono.since(since),
                _ => Duration::ZERO,
            };
            let identity = recognizer.key_for(store, info, fullscreen_for, wall, mono)?;
            let Some(game) = stats_game(recognizer, store, grouping, &identity) else {
                return Some(identity);
            };
            // La clé du jeu ne sert que tant que son programme compte encore
            // pour ce jeu : une fusion, une séparation ou une correction a pu
            // l'en sortir depuis.
            Some(match leads.get(&game) {
                Some(lead) if stats_game(recognizer, store, grouping, lead) == Some(game) => {
                    lead.clone()
                }
                _ => {
                    leads.insert(game, identity.clone());
                    identity
                }
            })
        });
        // Un jeu qui ne tourne plus rend sa clé : au prochain lancement, la
        // session prend le programme vu en premier cette fois-là.
        self.leads
            .retain(|_, key| observation.running.contains_key(key));
        self.watch(&observation);
        self.write(events);
        for (key, open) in &mut self.open {
            open.pids = observation
                .running
                .get(key)
                .map_or_else(Vec::new, |processes| {
                    processes.iter().map(|p| p.pid).collect()
                });
            // Un non reconnu que les catalogues connaissent désormais.
            if open.game.is_none() {
                open.game = self.recognizer.tracked(key).and_then(|t| t.game);
            }
        }
        let wrote = self.store.total_changes() != before || std::mem::take(&mut self.corrected);
        self.refresh(wrote, observation.wall);
        let poll = self.tracker.poll_interval();
        // Le sondage suivant ne laisse pas passer l'échéance d'une purge.
        let next = self.next_purge.map_or(poll, |at| {
            let left = u64::try_from(at - observation.wall.0).unwrap_or(0);
            poll.min(Duration::from_millis(left))
        });
        Tick { wrote, next }
    }

    /// Dernière observation : précision de la mesure, et plein écran au
    /// premier plan.
    fn watch(&mut self, observation: &Observation) {
        self.foreground = observation.foreground.clone();
        // Sous Wayland, seuls les programmes qui n'ont pas de fenêtre
        // XWayland rendent la mesure moins fine (research.md R5).
        self.degraded = observation.foreground == Foreground::Unknown
            || observation.last_input == LastInput::Unavailable
            || observation
                .running
                .values()
                .any(|processes| observation.foreground.holds(pids(processes)).is_none());
        self.fullscreen = match observation.foreground {
            Foreground::Process(pid) if self.probe.foreground.is_fullscreen(pid) == Some(true) => {
                match self.fullscreen {
                    Some((same, since)) if same == pid => Some((pid, since)),
                    _ => Some((pid, observation.mono)),
                }
            }
            _ => None,
        };
    }

    /// Écrit les événements du suivi. Une erreur d'écriture est dite, et
    /// l'événement perdu ; un début de session non écrit est rejoué avant
    /// l'événement suivant du programme.
    fn write(&mut self, events: Vec<TrackerEvent>) {
        for event in events {
            match event {
                TrackerEvent::Opened {
                    key,
                    started_at,
                    local_date,
                    utc_offset_min,
                    precision,
                } => self.open_row(
                    key,
                    PendingOpen {
                        started_at,
                        local_date,
                        utc_offset_min,
                        precision,
                    },
                ),
                TrackerEvent::Checkpoint { key, measure } => {
                    self.retry_open(&key);
                    let Some(open) = self.open.get_mut(&key) else {
                        continue;
                    };
                    match self.store.checkpoint_session(open.id, &progress(&measure)) {
                        Ok(()) => open.written_active_ms = measure.active_ms,
                        Err(e) => report(e),
                    }
                }
                TrackerEvent::Closed { key, measure } => {
                    self.retry_open(&key);
                    self.unopened.remove(&key);
                    let Some(open) = self.open.remove(&key) else {
                        continue;
                    };
                    if let Err(e) = self.store.close_session(open.id, &progress(&measure)) {
                        report(e);
                        continue;
                    }
                    if open.game.is_none() {
                        continue;
                    }
                    // Une relance à moins de 2 minutes rejoint la session
                    // d'avant (#110) ; un échec sera rattrapé au prochain
                    // démarrage.
                    if let Err(e) = self.store.coalesce_sessions_after(open.id) {
                        report(e);
                    }
                }
            }
        }
    }

    /// Ouvre la ligne de la session ; en cas d'échec, le début est gardé.
    fn open_row(&mut self, key: ProgramKey, start: PendingOpen) {
        let Some(tracked) = self.recognizer.tracked(&key) else {
            return;
        };
        let game = tracked.game;
        let opened = self.store.open_session(&NewSession {
            program_id: tracked.program,
            started_at_ms: start.started_at.0,
            local_date: &start.local_date,
            utc_offset_min: start.utc_offset_min,
            detection: tracked.detection,
            precision: start.precision,
        });
        match opened {
            Ok(id) => {
                self.open.insert(
                    key,
                    OpenSession {
                        id,
                        game,
                        started_at: start.started_at,
                        local_date: start.local_date,
                        written_active_ms: 0,
                        counted_active_ms: 0,
                        pids: Vec::new(),
                    },
                );
            }
            Err(e) => {
                report(e);
                self.unopened.insert(key, start);
            }
        }
    }

    fn retry_open(&mut self, key: &str) {
        if let Some(start) = self.unopened.remove(key) {
            self.open_row(key.to_owned(), start);
        }
    }

    /// Remet à jour ce que `live` lit sans interroger la base : après une
    /// écriture, quand le jour local change, ou pour un jeu qui vient de
    /// s'ouvrir. Une lecture en échec garde la dernière valeur lue, et sera
    /// refaite au sondage suivant : une erreur passagère de la base ne retire
    /// pas le jeu en cours de l'accueil ni du total du jour.
    fn refresh(&mut self, wrote: bool, now: Timestamp) {
        let reread = self.reread || wrote;
        let mut failed = false;
        if reread
            && let Some(count) = read_or_report(self.store.unrecognized_pending(), &mut failed)
        {
            self.unrecognized = count;
        }
        let date = self.tracker.local_date(now);
        if (reread || self.today.as_ref().is_none_or(|(day, _)| *day != date))
            && let Some(total) = read_or_report(self.store.today_active_ms(&date), &mut failed)
        {
            self.today = Some((date, total));
            for open in self.open.values_mut() {
                open.counted_active_ms = open.written_active_ms;
            }
        }
        if reread {
            self.reread_grouping(&mut failed);
        }
        let games: HashSet<GameId> = self.open.values().filter_map(|open| open.game).collect();
        if reread {
            self.names.retain(|game, _| games.contains(game));
        }
        for game in games {
            if (reread || !self.names.contains_key(&game))
                && let Some(name) = read_or_report(self.store.game_name(game), &mut failed)
            {
                self.names.insert(game, name);
            }
        }
        self.reread = failed;
    }

    /// Relit le nom et le jeu pour les stats de chaque jeu déjà lu ; un
    /// échec garde la dernière valeur, et `refresh` la relira.
    pub(crate) fn reread_names(&mut self) {
        let mut failed = false;
        let games: Vec<GameId> = self.names.keys().copied().collect();
        for game in games {
            if let Some(name) = read_or_report(self.store.game_name(game), &mut failed) {
                self.names.insert(game, name);
            }
        }
        self.reread_grouping(&mut failed);
        self.reread |= failed;
    }

    /// Relit le jeu pour les stats de chaque jeu d'origine déjà lu : un jeu
    /// qui n'existe plus est oublié, un échec garde la dernière valeur.
    fn reread_grouping(&mut self, failed: &mut bool) {
        let origins: Vec<GameId> = self.grouping.keys().copied().collect();
        for origin in origins {
            match read_or_report(self.store.stats_game(origin), failed) {
                Some(Some(game)) => {
                    self.grouping.insert(origin, game);
                }
                Some(None) => {
                    self.grouping.remove(&origin);
                }
                None => {}
            }
        }
    }

    /// État en direct pour l'interface (contracts/ipc.md).
    pub fn live(&self) -> Live {
        let now = self.probe.clock.now();
        let date = self.tracker.local_date(now);
        let mut today_active_ms = self
            .today
            .as_ref()
            .filter(|(day, _)| *day == date)
            .map_or(0, |(_, total)| *total);
        // Le temps des sessions ouvertes que le total lu compte déjà n'y est
        // pas ajouté une seconde fois : seulement ce qui a couru depuis.
        for (key, open) in &self.open {
            if self.shown(open).is_some()
                && open.local_date == date
                && let Some(measure) = self.tracker.measure(key, now)
            {
                today_active_ms += (measure.active_ms - open.counted_active_ms).max(0);
            }
        }
        Live {
            now: now.0,
            current: self.current(now),
            today_active_ms,
            unrecognized_pending: self.unrecognized,
            precision: if self.degraded {
                Precision::Degraded
            } else {
                Precision::Full
            },
            autostart: self.autostart.state(),
            // La boucle le remplit (`update.rs`) : l'agent ne va pas sur
            // Internet.
            update_available: None,
            update_ready: false,
        }
    }

    /// Un jeu a une session ouverte, ou que la base n'a pas encore pu
    /// ouvrir : une mise à jour l'interromprait.
    pub fn in_session(&self) -> bool {
        !self.unopened.is_empty() || self.open.values().any(|open| open.game.is_some())
    }

    /// Fait avancer le relevé des amis de la partie Steam en cours. L'écran
    /// relit la base au point de contrôle suivant, dans la minute.
    pub(crate) fn poll_friends(&mut self, friends: &mut Friends, now: Instant) {
        let (open, tracker) = (&self.open, &self.tracker);
        let playing = |store: &Store, app: Option<u32>| {
            open.iter().find_map(|(key, open)| {
                let apps = store
                    .steam_apps(open.game?)
                    .inspect_err(|e| report(e))
                    .ok()?;
                let is_it = app.map_or(!apps.is_empty(), |app| apps.contains(&app));
                if !is_it {
                    return None;
                }
                Some(Playing {
                    session: open.id,
                    started_at: open.started_at,
                    active_ms: tracker.settled_active_ms(key)?,
                })
            })
        };
        friends.poll(&mut self.store, playing, now);
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Le jeu de la session ouverte, s'il est affiché : ni un programme non
    /// reconnu, ni un jeu qui attend sa suppression (FR-026), ni un jeu dont
    /// le nom n'a encore jamais pu être lu. Lui seul compte dans l'état en
    /// direct.
    fn shown(&self, open: &OpenSession) -> Option<&GameName> {
        self.names.get(&open.game?)?.as_ref()
    }

    /// La session d'un jeu affiché dont un processus a le premier plan, sinon
    /// celle qui a le plus de temps actif.
    fn current(&self, now: Timestamp) -> Option<CurrentSession> {
        let (open, game, measure) = self
            .open
            .iter()
            .filter_map(|(key, open)| {
                Some((open, self.shown(open)?, self.tracker.measure(key, now)?))
            })
            .max_by_key(|(open, _, measure)| {
                let in_front = self.foreground.holds(open.pids.iter().copied()) == Some(true);
                (in_front, measure.active_ms)
            })?;
        Some(CurrentSession {
            game_id: game.id,
            name: game.name.clone(),
            session_started_at: open.started_at.0,
            active_ms: measure.active_ms,
        })
    }

    /// Quitter (FR-007) : chaque session se clôt sur sa vraie mesure, pas sur
    /// son dernier point de contrôle.
    pub fn stop(&mut self) {
        let events = self
            .tracker
            .close_all(self.probe.clock.now(), self.probe.clock.monotonic());
        self.probe.activity.set_gamepads_enabled(false);
        self.write(events);
    }
}

/// La valeur lue, ou `None` après avoir dit l'erreur et noté l'échec.
fn read_or_report<T>(result: tdj_store::Result<T>, failed: &mut bool) -> Option<T> {
    result.inspect_err(|_| *failed = true).map_err(report).ok()
}

/// Jeu pour les stats du programme suivi `key` : la cible de la fusion de
/// son jeu d'origine, s'il a été fusionné (FR-025), même pendant le délai
/// d'annulation d'une suppression. Lu en base au besoin et retenu dans
/// `grouping` ; un jeu jamais lu que la base ne peut pas lire reste sous
/// son jeu d'origine. `None` pour un programme non reconnu ou qui n'est
/// plus suivi.
fn stats_game(
    recognizer: &Recognizer,
    store: &Store,
    grouping: &mut HashMap<GameId, GameId>,
    key: &str,
) -> Option<GameId> {
    let origin = recognizer.tracked(key)?.game?;
    if let Some(game) = grouping.get(&origin) {
        return Some(*game);
    }
    match store.stats_game(origin) {
        Ok(Some(game)) => {
            grouping.insert(origin, game);
            Some(game)
        }
        Ok(None) => Some(origin),
        Err(e) => {
            report(e);
            Some(origin)
        }
    }
}

fn progress(measure: &Measure) -> SessionProgress {
    SessionProgress {
        ended_at_ms: measure.ended_at.0,
        active_ms: measure.active_ms,
        launched_ms: measure.launched_ms,
        precision: measure.precision,
    }
}

/// Inscrit le démarrage automatique au premier lancement, puis le réécrit à
/// chaque lancement tant qu'il est actif : l'entrée suit l'app déplacée. Un
/// démarrage désactivé, ou supprimé après le premier lancement, n'est jamais
/// refait (FR-016). La trace du premier lancement n'est posée qu'une fois
/// l'entrée active : un OS qui ne la prend pas sera réessayé (FR-001).
fn ensure_autostart(autostart: &impl Autostart, store: &Store, now: Timestamp) {
    let first = match store.app_state(AUTOSTART_KEY) {
        Ok(trace) => trace.is_none_or(|at| at.is_empty()),
        Err(e) => return report(e),
    };
    if !first && autostart.state() != AutostartState::Enabled {
        return;
    }
    if let Err(e) = autostart.register() {
        return report(format!("démarrage automatique : {e}"));
    }
    if first
        && autostart.state() == AutostartState::Enabled
        && let Err(e) = store.set_app_state(AUTOSTART_KEY, &now.0.to_string())
    {
        report(e);
    }
}

/// Le prochain lancement vaut un premier : il inscrit le démarrage
/// automatique.
#[cfg(windows)]
pub(crate) fn forget_autostart(store: &Store) {
    if let Err(e) = store.set_app_state(AUTOSTART_KEY, "") {
        report(e);
    }
}

#[cfg(test)]
mod tests;
