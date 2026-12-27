//! Moteur de suivi (T018, T019) : des observations datées aux sessions.
//!
//! Le [`Tracker`] est une machine à états pure. À chaque sondage, il reçoit
//! une [`Observation`] (programmes suivis qui tournent, premier plan, dernière
//! action, événements de veille) et rend des [`TrackerEvent`] que l'agent
//! écrit en base. Il ne classe pas les programmes : il suit ceux qu'on lui
//! donne, jeux ou non reconnus (le classement est le lot L05).
//!
//! Règles de la spec :
//! - le temps lancé court tant que le programme tourne (horloge monotone) ;
//! - le temps actif compte le premier plan quand l'utilisateur a agi dans les
//!   5 dernières minutes ; après plus de 5 minutes sans action, il s'arrête à
//!   la dernière action (FR-050). Une action à la manette compte (FR-051).
//!   Seul le programme au premier plan accumule du temps actif (FR-052) ;
//! - la veille close les sessions au dernier sondage d'avant, et un jeu qui
//!   tourne encore au réveil ouvre une nouvelle session (FR-053) ;
//! - une session appartient au jour local de son début (FR-054) ;
//! - sans premier plan ou sans mesure de l'activité, la mesure est dégradée
//!   (FR-056).

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::tz::TimeZone;

use crate::clock::{Clock, Monotonic, Timestamp};
use crate::model::Precision;
use crate::platform::{
    ActivitySource, Foreground, ForegroundSource, LastInput, PowerEvent, PowerEvents, ProcessInfo,
    ProcessSource,
};

/// Sondage pendant qu'une session est ouverte (T019).
pub const POLL_ACTIVE: Duration = Duration::from_secs(5);
/// Sondage quand rien n'est suivi.
pub const POLL_IDLE: Duration = Duration::from_secs(10);
/// Intervalle des points de contrôle d'une session ouverte (FR-007, R3).
pub const CHECKPOINT_EVERY: Duration = Duration::from_secs(60);
/// Inactivité au-delà de laquelle le temps actif s'arrête (FR-050).
pub const INACTIVITY: Duration = Duration::from_secs(5 * 60);
/// Deux sessions d'un même jeu séparées de moins de cet écart n'en font
/// qu'une : le jeu s'est fermé et relancé presque aussitôt (FR-006, choix
/// du mainteneur).
pub const RELAUNCH_GAP: Duration = Duration::from_secs(2 * 60);

/// Écart en dessous duquel deux heures de dernière action rendues par le
/// système désignent la même action (voir le contrat `ActivitySource`).
pub const ACTION_JITTER: Duration = Duration::from_secs(1);
/// Un sondage manqué de plus de trois intervalles signale une veille (R9).
const SLEEP_FACTOR: u32 = 3;

/// Clé d'une session suivie : l'identité en base (`program.identity`) du
/// programme qui la porte. Les programmes d'un même jeu partagent celle du
/// premier vu, et leurs processus se suivent ensemble (FR-003).
pub type ProgramKey = String;

/// Ce qu'un sondage a vu.
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub wall: Timestamp,
    pub mono: Monotonic,
    /// Programmes suivis qui tournent, avec leurs processus.
    pub running: BTreeMap<ProgramKey, Vec<RunningProcess>>,
    pub foreground: Foreground,
    pub last_input: LastInput,
    pub power: Vec<PowerEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub started_at: Option<Timestamp>,
}

/// Mesures d'une session à un instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measure {
    pub ended_at: Timestamp,
    pub active_ms: i64,
    pub launched_ms: i64,
    pub precision: Precision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerEvent {
    Opened {
        key: ProgramKey,
        started_at: Timestamp,
        /// Date locale du début, `AAAA-MM-JJ` (FR-054).
        local_date: String,
        utc_offset_min: i32,
        precision: Precision,
    },
    /// Point de contrôle d'une session ouverte (FR-007).
    Checkpoint {
        key: ProgramKey,
        measure: Measure,
    },
    Closed {
        key: ProgramKey,
        measure: Measure,
    },
}

#[derive(Debug, Clone)]
struct Session {
    launched: Duration,
    /// Temps actif acquis.
    active: Duration,
    /// Premier plan accumulé depuis la dernière action, acquis seulement si
    /// une autre action suit à moins de 5 minutes, ou si la session se clôt
    /// moins de 5 minutes après la dernière action.
    pending: Duration,
    /// L'activité n'a pas pu être lue à un sondage (FR-056).
    input_lost: bool,
    /// Le premier plan n'a pas pu être lu à un sondage (FR-056).
    front_unknown: bool,
    /// Sous Wayland, le programme n'était pas client de XWayland à un
    /// sondage : jeu Wayland natif, ou jeu XWayland avant sa fenêtre.
    front_guessed: bool,
    /// La source du premier plan a vu le programme comme client X.
    window_seen: bool,
    last_checkpoint: Monotonic,
}

impl Session {
    /// Un programme qui n'était pas client de XWayland ne dégrade la mesure
    /// que s'il ne l'est jamais devenu : sinon, il n'avait pas encore de
    /// fenêtre (research.md R5).
    fn precision(&self) -> Precision {
        if self.input_lost || self.front_unknown || (self.front_guessed && !self.window_seen) {
            Precision::Degraded
        } else {
            Precision::Full
        }
    }

    fn see(&mut self, foreground: &Foreground, processes: &[RunningProcess], input_known: bool) {
        self.input_lost |= !input_known;
        if foreground.holds(pids(processes)).is_none() {
            match foreground {
                Foreground::Unknown => self.front_unknown = true,
                _ => self.front_guessed = true,
            }
        }
        self.window_seen |= foreground.shows(pids(processes));
    }

    fn measure(&self, ended_at: Timestamp) -> Measure {
        Measure {
            ended_at,
            // Les points de contrôle comptent le premier plan en attente : un
            // arrêt brutal ne perd pas ces minutes (FR-007).
            active_ms: millis(self.active + self.pending),
            launched_ms: millis(self.launched),
            precision: self.precision(),
        }
    }
}

fn millis(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

fn wall_gap(later: Timestamp, earlier: Timestamp) -> Duration {
    Duration::from_millis(u64::try_from(later.0 - earlier.0).unwrap_or(0))
}

#[derive(Debug, Clone)]
pub struct Tracker {
    tz: TimeZone,
    sessions: BTreeMap<ProgramKey, Session>,
    last_tick: Option<(Timestamp, Monotonic)>,
    /// Dernière heure d'action rendue par le système : une autre heure est
    /// une nouvelle action.
    last_input: Option<Timestamp>,
    /// Dernière action, sur l'horloge monotone : une heure murale remise en
    /// arrière ne la rend pas récente pour autant.
    last_action: Option<ActionAt>,
}

/// Instant d'une action en millisecondes sur l'échelle de l'horloge
/// monotone. Il peut précéder son origine (action d'avant le démarrage de
/// l'agent), d'où un entier signé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ActionAt(i64);

/// Ce qui sépare un instant du sondage d'avant.
#[derive(Clone, Copy)]
enum Gap {
    Elapsed(Duration),
    /// Le système a dormi : rien ne compte après `before`, le dernier sondage.
    Slept {
        before: Timestamp,
    },
}

impl ActionAt {
    fn of(mono: Monotonic) -> ActionAt {
        ActionAt(millis(mono.0))
    }

    /// Durée de `self` à `later`, nulle si `later` est avant.
    fn until(self, later: ActionAt) -> Duration {
        Duration::from_millis(u64::try_from(later.0.saturating_sub(self.0)).unwrap_or(0))
    }
}

impl Tracker {
    /// `tz` donne la date locale du début des sessions (`TimeZone::system()`
    /// en vrai, un fuseau fixé dans les tests).
    pub fn new(tz: TimeZone) -> Tracker {
        Tracker {
            tz,
            sessions: BTreeMap::new(),
            last_tick: None,
            last_input: None,
            last_action: None,
        }
    }

    /// Délai jusqu'au prochain sondage (T019).
    pub fn poll_interval(&self) -> Duration {
        if self.sessions.is_empty() {
            POLL_IDLE
        } else {
            POLL_ACTIVE
        }
    }

    /// Mesure en cours d'une session ouverte, temps en attente compris : ce que
    /// le prochain point de contrôle écrirait.
    pub fn measure(&self, key: &str, at: Timestamp) -> Option<Measure> {
        self.sessions.get(key).map(|session| session.measure(at))
    }

    /// Temps actif acquis d'une session ouverte, sans les minutes en attente
    /// que le suivi peut encore retirer : il ne recule jamais.
    pub fn settled_active_ms(&self, key: &str) -> Option<i64> {
        self.sessions.get(key).map(|session| millis(session.active))
    }

    /// Date locale de `at`, `AAAA-MM-JJ` (FR-054).
    pub fn local_date(&self, at: Timestamp) -> String {
        jiff::Timestamp::from_millisecond(at.0)
            .map(|ts| self.tz.to_datetime(ts).date().to_string())
            .unwrap_or_else(|_| "1970-01-01".to_owned())
    }

    /// Clôt toutes les sessions sur leur vraie mesure, sans attendre un
    /// sondage où plus rien ne tourne : l'arrêt de l'agent (FR-007). Le temps
    /// depuis le dernier sondage compte comme lancé ; après une veille, tout se
    /// clôt au dernier sondage d'avant (FR-053). Fermées moins de 5 minutes
    /// après la dernière action, elles gardent le premier plan en attente.
    pub fn close_all(&mut self, wall: Timestamp, mono: Monotonic) -> Vec<TrackerEvent> {
        let gap = self.gap(wall, mono);
        std::mem::take(&mut self.sessions)
            .into_iter()
            .map(|(key, mut session)| {
                let measure = match gap {
                    Gap::Slept { before } => session.measure(before),
                    Gap::Elapsed(elapsed) => {
                        session.launched += elapsed;
                        self.close(session, wall, mono)
                    }
                };
                TrackerEvent::Closed { key, measure }
            })
            .collect()
    }

    /// Temps écoulé depuis le sondage d'avant, ou veille entre les deux.
    fn gap(&self, wall: Timestamp, mono: Monotonic) -> Gap {
        match self.last_tick {
            None => Gap::Elapsed(Duration::ZERO),
            Some((before, before_mono)) => {
                let expected = self.poll_interval() * SLEEP_FACTOR;
                if mono.since(before_mono) > expected || wall_gap(wall, before) > expected {
                    Gap::Slept { before }
                } else {
                    Gap::Elapsed(mono.since(before_mono))
                }
            }
        }
    }

    /// Abandonne la session de `key` sans la clore : sa ligne a été effacée
    /// (« Supprimer le jeu », FR-026). Si le programme tourne encore, le
    /// sondage suivant ouvre une nouvelle session, qui repart de zéro.
    pub fn forget(&mut self, key: &str) {
        self.sessions.remove(key);
    }

    /// Abandonne toutes les sessions sans les clore (« Tout effacer »,
    /// FR-026).
    pub fn forget_all(&mut self) {
        self.sessions.clear();
    }

    /// Une session est ouverte : l'écoute des manettes doit l'être aussi.
    pub fn is_tracking(&self) -> bool {
        !self.sessions.is_empty()
    }

    pub fn observe(&mut self, obs: &Observation) -> Vec<TrackerEvent> {
        let mut events = Vec::new();

        // 1. Temps écoulé depuis le sondage d'avant, ou veille.
        let mut suspending = obs.power.contains(&PowerEvent::Suspending);
        let elapsed = match self.gap(obs.wall, obs.mono) {
            Gap::Elapsed(elapsed) => elapsed,
            Gap::Slept { before } => {
                // La veille est passée : rien à clore de plus après.
                suspending = false;
                // FR-053 : tout se clôt au dernier sondage d'avant la veille.
                for (key, session) in std::mem::take(&mut self.sessions) {
                    events.push(TrackerEvent::Closed {
                        key,
                        measure: session.measure(before),
                    });
                }
                Duration::ZERO
            }
        };

        // 2. Activité de l'utilisateur, ramenée sur l'horloge monotone.
        let (new_action, input_known) = match obs.last_input {
            LastInput::At(at) if self.last_input != Some(at) => {
                self.last_input = Some(at);
                let ago = obs.wall.0.saturating_sub(at.0).max(0);
                let candidate = ActionAt(ActionAt::of(obs.mono).0.saturating_sub(ago));
                // Un système qui donne une durée d'inactivité, et non l'heure
                // de l'action, rend une heure qui tremble de quelques
                // millisecondes d'un tick à l'autre : ce n'est pas une action.
                let moved = self
                    .last_action
                    .is_none_or(|last| candidate.0 > last.0 + millis(ACTION_JITTER));
                (moved.then_some(candidate), true)
            }
            LastInput::At(_) => (None, true),
            LastInput::Unavailable => (None, false),
        };
        let previous_action = self.last_action;
        if new_action.is_some() {
            self.last_action = new_action;
        }

        // 3. Sessions ouvertes : accumulation, ou clôture.
        let keys: Vec<ProgramKey> = self.sessions.keys().cloned().collect();
        for key in keys {
            let Some(processes) = obs.running.get(&key) else {
                let mut session = self.sessions.remove(&key).expect("clé lue plus haut");
                // Fermé moins de 5 minutes après la dernière action : le
                // joueur jouait jusqu'à la fermeture.
                session.launched += elapsed;
                events.push(TrackerEvent::Closed {
                    key,
                    measure: self.close(session, obs.wall, obs.mono),
                });
                continue;
            };
            let front = if obs.foreground.holds(pids(processes)).unwrap_or(true) {
                elapsed
            } else {
                Duration::ZERO
            };
            let recent = self.recent_action(obs.mono);
            let session = self.sessions.get_mut(&key).expect("clé lue plus haut");
            session.launched += elapsed;
            session.see(&obs.foreground, processes, input_known);
            if !input_known {
                session.active += front;
                session.active += std::mem::take(&mut session.pending);
            } else if let Some(at) = new_action {
                let gap = previous_action.map_or(Duration::MAX, |p| p.until(at));
                if gap <= INACTIVITY {
                    session.active += std::mem::take(&mut session.pending) + front;
                } else {
                    // Après une longue pause, seul compte ce qui suit l'action.
                    session.pending = Duration::ZERO;
                    session.active += front.min(at.until(ActionAt::of(obs.mono)));
                }
            } else if recent {
                session.pending += front;
            } else {
                // Plus de 5 minutes sans action : le temps actif s'arrête à
                // la dernière action, l'attente est perdue.
                session.pending = Duration::ZERO;
            }
        }

        // Le système s'endort : tout se clôt maintenant, et rien ne s'ouvre
        // avant le réveil, pour ne pas écrire de session vide (FR-053).
        if suspending {
            for (key, session) in std::mem::take(&mut self.sessions) {
                let measure = self.close(session, obs.wall, obs.mono);
                events.push(TrackerEvent::Closed { key, measure });
            }
            self.last_tick = Some((obs.wall, obs.mono));
            return events;
        }

        // 4. Programmes qui viennent d'apparaître.
        for (key, processes) in &obs.running {
            if self.sessions.contains_key(key) {
                continue;
            }
            let started_at = self.start_time(obs, processes);
            let launched_before = wall_gap(obs.wall, started_at);
            let local_date = self.local_date(started_at);
            let utc_offset_min = jiff::Timestamp::from_millisecond(started_at.0)
                .map_or(0, |ts| self.tz.to_offset(ts).seconds() / 60);
            let mut session = Session {
                launched: launched_before,
                active: Duration::ZERO,
                pending: Duration::ZERO,
                input_lost: false,
                front_unknown: false,
                front_guessed: false,
                window_seen: false,
                last_checkpoint: obs.mono,
            };
            session.see(&obs.foreground, processes, input_known);
            events.push(TrackerEvent::Opened {
                key: key.clone(),
                started_at,
                local_date,
                utc_offset_min,
                precision: session.precision(),
            });
            // Le jeu lancé depuis le sondage d'avant et déjà au premier plan :
            // ces secondes comptent comme le reste, à la prochaine action.
            (session.active, session.pending) =
                if !obs.foreground.holds(pids(processes)).unwrap_or(true) {
                    (Duration::ZERO, Duration::ZERO)
                } else if !input_known {
                    (launched_before, Duration::ZERO)
                } else if self.recent_action(obs.mono) {
                    (Duration::ZERO, launched_before)
                } else {
                    (Duration::ZERO, Duration::ZERO)
                };
            self.sessions.insert(key.clone(), session);
        }

        // 5. Points de contrôle (T019).
        for (key, session) in &mut self.sessions {
            if obs.mono.since(session.last_checkpoint) >= CHECKPOINT_EVERY {
                session.last_checkpoint = obs.mono;
                events.push(TrackerEvent::Checkpoint {
                    key: key.clone(),
                    measure: session.measure(obs.wall),
                });
            }
        }

        self.last_tick = Some((obs.wall, obs.mono));
        events
    }

    fn recent_action(&self, now: Monotonic) -> bool {
        self.last_action
            .is_some_and(|at| at.until(ActionAt::of(now)) <= INACTIVITY)
    }

    /// Clôt une session à ce sondage. Fermée moins de 5 minutes après la
    /// dernière action, le joueur jouait jusqu'au bout : l'attente compte.
    fn close(&self, mut session: Session, wall: Timestamp, mono: Monotonic) -> Measure {
        if self.recent_action(mono) {
            session.active += std::mem::take(&mut session.pending);
        }
        session.pending = Duration::ZERO;
        session.measure(wall)
    }

    /// Début réel d'une session : la création du plus ancien de ses processus
    /// si elle a eu lieu depuis le sondage d'avant (FR-005), sinon l'instant du
    /// sondage (agent lancé après le jeu, réveil d'une veille).
    fn start_time(&self, obs: &Observation, processes: &[RunningProcess]) -> Timestamp {
        let created = processes.iter().filter_map(|p| p.started_at).min();
        match (created, self.last_tick) {
            (Some(created), Some((previous, _))) if created >= previous && created <= obs.wall => {
                created
            }
            _ => obs.wall,
        }
    }
}

/// Pids d'un programme, pour [`Foreground::holds`] et [`Foreground::shows`].
/// Un programme dont on ne sait pas s'il a le premier plan compte comme s'il
/// l'avait.
pub fn pids(processes: &[RunningProcess]) -> impl Iterator<Item = u32> + '_ {
    processes.iter().map(|p| p.pid)
}

/// Lit les sources du système et en fait une [`Observation`]. `classify`
/// rend la clé d'un processus à suivre, ou `None` pour l'ignorer.
pub struct Probe<C, P, F, A, W> {
    pub clock: C,
    pub processes: P,
    pub foreground: F,
    pub activity: A,
    pub power: W,
}

impl<C, P, F, A, W> Probe<C, P, F, A, W>
where
    C: Clock,
    P: ProcessSource,
    F: ForegroundSource,
    A: ActivitySource,
    W: PowerEvents,
{
    pub fn observe(
        &mut self,
        mut classify: impl FnMut(&ProcessInfo) -> Option<ProgramKey>,
    ) -> Observation {
        let mut running: BTreeMap<ProgramKey, Vec<RunningProcess>> = BTreeMap::new();
        for info in self.processes.snapshot() {
            if let Some(key) = classify(&info) {
                running.entry(key).or_default().push(RunningProcess {
                    pid: info.pid,
                    started_at: info.started_at,
                });
            }
        }
        Observation {
            wall: self.clock.now(),
            mono: self.clock.monotonic(),
            running,
            foreground: self.foreground.current(),
            last_input: self.activity.last_input(),
            power: self.power.drain(),
        }
    }

    /// Un sondage complet : observe, fait avancer `tracker`, et n'écoute les
    /// manettes que pendant une session (contracts/platform.md).
    pub fn step(
        &mut self,
        tracker: &mut Tracker,
        classify: impl FnMut(&ProcessInfo) -> Option<ProgramKey>,
    ) -> (Observation, Vec<TrackerEvent>) {
        let observation = self.observe(classify);
        let events = tracker.observe(&observation);
        self.activity.set_gamepads_enabled(tracker.is_tracking());
        (observation, events)
    }
}
