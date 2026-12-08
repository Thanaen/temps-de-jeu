//! Moteur de l'agent (T036) : un sondage après l'autre, des processus du
//! système aux sessions en base et à l'état en direct de l'interface.
//!
//! [`Agent`] ne connaît ni le socket ni les fils : `tick` fait un sondage,
//! `live` décrit l'état, `stop` clôt les sessions. La boucle qui les appelle
//! est dans `lib.rs`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;
use std::time::Duration;

use jiff::tz::TimeZone;
use tdj_core::clock::{Clock, Monotonic, Timestamp};
use tdj_core::model::{GameId, Precision, SessionId};
use tdj_core::platform::{
    ActivitySource, Autostart, Foreground, ForegroundSource, LastInput, PowerEvents, ProcessSource,
};
use tdj_core::protocol::{CurrentSession, Live};
use tdj_core::tracker::{Measure, Observation, Probe, ProgramKey, Tracker, TrackerEvent};
use tdj_launchers::LauncherCatalog;
use tdj_store::{NewSession, SessionProgress, Store};

use crate::recognize::Recognizer;

/// Clé de `app_state` posée quand l'agent a inscrit le démarrage automatique.
/// Une fois posée, il ne l'inscrit plus : désactivé depuis l'OS, il le reste
/// (FR-016).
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
    /// Processus du programme au dernier sondage.
    pids: Vec<u32>,
}

pub struct Agent<C, P, F, A, W, S> {
    probe: Probe<C, P, F, A, W>,
    autostart: S,
    tracker: Tracker,
    store: Store,
    recognizer: Recognizer,
    tz: TimeZone,
    open: BTreeMap<ProgramKey, OpenSession>,
    /// Processus au premier plan en plein écran, et depuis quand (R8, règle 6).
    fullscreen: Option<(u32, Monotonic)>,
    foreground: Foreground,
    degraded: bool,
    /// Nom affiché des jeux en cours, par jeu d'origine.
    names: HashMap<GameId, (GameId, String)>,
    /// Temps actif écrit du jour, sessions ouvertes comprises.
    today: Option<(String, i64)>,
    unrecognized: u32,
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
    /// Clôt les sessions restées ouvertes par un arrêt brutal et purge les
    /// échéances passées (FR-007), puis, au tout premier lancement, inscrit
    /// le démarrage automatique (FR-001).
    pub fn start(
        probe: Probe<C, P, F, A, W>,
        autostart: S,
        mut store: Store,
        catalogs: Vec<Box<dyn LauncherCatalog>>,
        tz: TimeZone,
    ) -> tdj_store::Result<Agent<C, P, F, A, W, S>> {
        let now = probe.clock.now();
        store.on_agent_start(now.0)?;
        register_autostart_once(&autostart, &store, now);
        let recognizer = Recognizer::new(catalogs, probe.clock.monotonic());
        let unrecognized = store.unrecognized_pending()?;
        Ok(Agent {
            probe,
            autostart,
            tracker: Tracker::new(tz.clone()),
            store,
            recognizer,
            tz,
            open: BTreeMap::new(),
            fullscreen: None,
            foreground: Foreground::Other,
            degraded: false,
            names: HashMap::new(),
            today: None,
            unrecognized,
        })
    }

    /// Un sondage : observe le système, fait avancer le suivi et écrit les
    /// sessions. Une erreur d'écriture est dite et n'arrête rien.
    pub fn tick(&mut self) -> Tick {
        let mono = self.probe.clock.monotonic();
        let wall = self.probe.clock.now();
        self.recognizer.refresh_if_due(mono);
        let fullscreen = self.fullscreen;
        let (recognizer, store) = (&mut self.recognizer, &mut self.store);
        let observation = self.probe.observe(|info| {
            let fullscreen_for = match fullscreen {
                Some((pid, since)) if pid == info.pid => mono.since(since),
                _ => Duration::ZERO,
            };
            recognizer.key_for(store, info, fullscreen_for, wall)
        });
        let events = self.tracker.observe(&observation);
        self.probe
            .activity
            .set_gamepads_enabled(self.tracker.is_tracking());
        self.watch(&observation);

        let mut wrote = self.recognizer.take_wrote();
        wrote |= self.write(events);
        for (key, open) in &mut self.open {
            open.pids = observation
                .running
                .get(key)
                .map_or_else(Vec::new, |processes| {
                    processes.iter().map(|p| p.pid).collect()
                });
        }
        self.refresh(wrote, observation.wall);
        Tick {
            wrote,
            next: self.tracker.poll_interval(),
        }
    }

    /// Dernière observation : précision de la mesure, et plein écran au
    /// premier plan.
    fn watch(&mut self, observation: &Observation) {
        self.foreground = observation.foreground;
        self.degraded = observation.foreground == Foreground::Unknown
            || observation.last_input == LastInput::Unavailable;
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

    /// Écrit les événements du suivi. Rend vrai si la base a changé.
    fn write(&mut self, events: Vec<TrackerEvent>) -> bool {
        let mut wrote = false;
        for event in events {
            match event {
                TrackerEvent::Opened {
                    key,
                    started_at,
                    local_date,
                    utc_offset_min,
                    precision,
                } => {
                    let Some(tracked) = self.recognizer.tracked(&key) else {
                        continue;
                    };
                    let game = tracked.game;
                    let id = self.store.open_session(&NewSession {
                        program_id: tracked.program,
                        started_at_ms: started_at.0,
                        local_date: &local_date,
                        utc_offset_min,
                        detection: tracked.detection,
                        precision,
                    });
                    match id {
                        Ok(id) => {
                            wrote = true;
                            self.open.insert(
                                key,
                                OpenSession {
                                    id,
                                    game,
                                    started_at,
                                    local_date,
                                    written_active_ms: 0,
                                    pids: Vec::new(),
                                },
                            );
                        }
                        Err(e) => report(e),
                    }
                }
                TrackerEvent::Checkpoint { key, measure } => {
                    let Some(open) = self.open.get_mut(&key) else {
                        continue;
                    };
                    match self.store.checkpoint_session(open.id, &progress(&measure)) {
                        Ok(()) => {
                            open.written_active_ms = measure.active_ms;
                            wrote = true;
                        }
                        Err(e) => report(e),
                    }
                }
                TrackerEvent::Closed { key, measure } => {
                    let Some(open) = self.open.remove(&key) else {
                        continue;
                    };
                    match self.store.close_session(open.id, &progress(&measure)) {
                        Ok(()) => wrote = true,
                        Err(e) => report(e),
                    }
                }
            }
        }
        wrote
    }

    /// Remet à jour ce que `live` lit sans interroger la base : après une
    /// écriture, ou quand le jour local change.
    fn refresh(&mut self, wrote: bool, now: Timestamp) {
        if wrote {
            self.names.clear();
            self.today = None;
            match self.store.unrecognized_pending() {
                Ok(count) => self.unrecognized = count,
                Err(e) => report(e),
            }
        }
        let date = self.local_date(now);
        if self.today.as_ref().is_none_or(|(day, _)| *day != date) {
            match self.store.today_active_ms(&date) {
                Ok(total) => self.today = Some((date, total)),
                Err(e) => report(e),
            }
        }
        for game in self.open.values().filter_map(|open| open.game) {
            if self.names.contains_key(&game) {
                continue;
            }
            match self.store.game_name(game) {
                Ok(Some(name)) => {
                    self.names.insert(game, name);
                }
                Ok(None) => {}
                Err(e) => report(e),
            }
        }
    }

    /// État en direct pour l'interface (contracts/ipc.md).
    pub fn live(&self) -> Live {
        let now = self.probe.clock.now();
        let date = self.local_date(now);
        let mut today_active_ms = self
            .today
            .as_ref()
            .filter(|(day, _)| *day == date)
            .map_or(0, |(_, total)| *total);
        // Le temps déjà écrit des sessions ouvertes est dans le total : on
        // n'y ajoute que ce qui a couru depuis.
        for (key, open) in &self.open {
            if open.game.is_some()
                && open.local_date == date
                && let Some(measure) = self.tracker.measure(key, now)
            {
                today_active_ms += (measure.active_ms - open.written_active_ms).max(0);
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
            // Les mises à jour arrivent avec le lot qui les vérifie.
            update_available: None,
        }
    }

    /// La session d'un jeu dont un processus a le premier plan, sinon celle
    /// qui a le plus de temps actif. Les programmes non reconnus n'y sont pas.
    fn current(&self, now: Timestamp) -> Option<CurrentSession> {
        let (open, measure) = self
            .open
            .iter()
            .filter(|(_, open)| open.game.is_some())
            .filter_map(|(key, open)| Some((open, self.tracker.measure(key, now)?)))
            .max_by_key(|(open, measure)| {
                let in_front = matches!(self.foreground,
                    Foreground::Process(pid) if open.pids.contains(&pid));
                (in_front, measure.active_ms)
            })?;
        let (game_id, name) = self.names.get(&open.game?)?.clone();
        Some(CurrentSession {
            game_id,
            name,
            session_started_at: open.started_at.0,
            active_ms: measure.active_ms,
        })
    }

    /// Quitter (FR-007) : un dernier sondage où plus rien ne tourne clôt
    /// chaque session sur sa vraie mesure, pas sur son dernier point de
    /// contrôle.
    pub fn stop(&mut self) {
        let last = Observation {
            wall: self.probe.clock.now(),
            mono: self.probe.clock.monotonic(),
            running: BTreeMap::new(),
            foreground: Foreground::Other,
            last_input: self.probe.activity.last_input(),
            power: Vec::new(),
        };
        let events = self.tracker.observe(&last);
        self.probe.activity.set_gamepads_enabled(false);
        self.write(events);
    }

    fn local_date(&self, at: Timestamp) -> String {
        jiff::Timestamp::from_millisecond(at.0)
            .map(|ts| self.tz.to_datetime(ts).date().to_string())
            .unwrap_or_else(|_| "1970-01-01".to_owned())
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

fn register_autostart_once(autostart: &impl Autostart, store: &Store, now: Timestamp) {
    match store.app_state(AUTOSTART_KEY) {
        Ok(Some(_)) => {}
        // Sans trace d'une inscription, c'est le premier lancement. En cas
        // d'échec on réessaiera au suivant : FR-001 le demande.
        Ok(None) => match autostart.register() {
            Ok(()) => {
                if let Err(e) = store.set_app_state(AUTOSTART_KEY, &now.0.to_string()) {
                    report(e);
                }
            }
            Err(e) => report(format!("démarrage automatique : {e}")),
        },
        Err(e) => report(e),
    }
}

fn report(e: impl Display) {
    eprintln!("temps-de-jeu : {e}");
}

#[cfg(test)]
mod tests;
