//! Sources factices pilotées par un scénario daté (T013, research.md R14).
//!
//! Disponibles avec la fonction `testing` du crate. Un [`World`] tient l'état
//! simulé du système ; on y programme des événements à des instants donnés,
//! puis on avance le temps. Les sources rendues par le monde lisent toutes le
//! même état.
//!
//! ```
//! use std::time::Duration;
//! use tdj_core::clock::{Clock, Timestamp};
//! use tdj_core::platform::{Foreground, ForegroundSource, ProcessSource};
//! use tdj_core::testing::{Event, World, process};
//!
//! let mut world = World::new(Timestamp(1_000_000));
//! world
//!     .at(Duration::ZERO, Event::Start(process(7, "C:/Jeux/Hades/Hades.exe")))
//!     .at(Duration::ZERO, Event::Foreground(Foreground::Process(7)))
//!     .at(Duration::from_secs(60), Event::Stop(7));
//! let mut processes = world.processes();
//! world.advance(Duration::from_secs(30));
//! assert_eq!(processes.snapshot().len(), 1);
//! world.advance(Duration::from_secs(30));
//! assert!(processes.snapshot().is_empty());
//! assert_eq!(world.clock().now(), Timestamp(1_060_000));
//! ```

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::clock::{Clock, Monotonic, Timestamp};
use crate::platform::{
    ActivitySource, Autostart, AutostartState, Foreground, ForegroundSource, HourCycle, LastInput,
    PowerEvent, PowerEvents, ProcessInfo, ProcessSource, Regional, RegionalSettings, Weekday,
};
use crate::tracker::Probe;

/// Un [`Probe`] sur les sources factices d'un [`World`].
pub type FakeProbe = Probe<FakeClock, FakeProcesses, FakeForeground, FakeActivity, FakePower>;

/// Ce qui peut arriver au système simulé.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Un processus apparaît (remplace celui qui aurait le même pid). Son
    /// heure de création est l'instant de l'événement, sauf si elle est donnée.
    Start(ProcessInfo),
    /// Un processus se termine.
    Stop(u32),
    Foreground(Foreground),
    /// Plein écran ou non pour la fenêtre d'un processus (`None` : inconnu).
    Fullscreen(u32, Option<bool>),
    /// Une action au clavier, à la souris ou à la manette, à cet instant.
    Input,
    /// La mesure de l'activité devient impossible (FR-056).
    InputUnavailable,
    /// Le système ne donne qu'une durée d'inactivité : l'heure de la
    /// dernière action, recalculée à chaque lecture, tremble de quelques
    /// millisecondes (`GetLastInputInfo`, `CGEventSource…`, XScreenSaver).
    JitteryInput,
    Power(PowerEvent),
    /// L'heure murale saute (changement manuel, synchronisation, réveil
    /// après une veille) ; l'horloge monotone ne bouge pas.
    WallJump(i64),
    Autostart(AutostartState),
}

/// Processus d'un exécutable natif, sans parent connu.
pub fn process(pid: u32, exe_path: &str) -> ProcessInfo {
    ProcessInfo {
        pid,
        parent_pid: None,
        exe_path: PathBuf::from(exe_path),
        started_at: None,
        steam_app_id: None,
        runs_under_wine: false,
    }
}

#[derive(Debug)]
struct State {
    wall_ms: i64,
    elapsed: Duration,
    /// Événements à venir, par instant (temps écoulé depuis le début) puis
    /// par ordre de programmation.
    scheduled: BTreeMap<(Duration, u64), Event>,
    next_seq: u64,
    processes: BTreeMap<u32, ProcessInfo>,
    foreground: Foreground,
    fullscreen: BTreeMap<u32, Option<bool>>,
    last_input: LastInput,
    power: Vec<PowerEvent>,
    gamepads_enabled: bool,
    /// Lectures de l'activité tremblantes, et leur nombre.
    jitter: Option<u32>,
    autostart: AutostartState,
    regional: RegionalSettings,
}

impl State {
    fn move_to(&mut self, elapsed: Duration) {
        let step = elapsed.saturating_sub(self.elapsed);
        self.wall_ms += i64::try_from(step.as_millis()).unwrap_or(i64::MAX);
        self.elapsed = elapsed;
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::Start(mut info) => {
                // Comme le système : l'heure de création est celle du lancement.
                info.started_at.get_or_insert(Timestamp(self.wall_ms));
                self.processes.insert(info.pid, info);
            }
            Event::Stop(pid) => {
                self.processes.remove(&pid);
                self.fullscreen.remove(&pid);
                if self.foreground == Foreground::Process(pid) {
                    self.foreground = Foreground::Other;
                }
            }
            Event::Foreground(foreground) => self.foreground = foreground,
            Event::Fullscreen(pid, value) => {
                self.fullscreen.insert(pid, value);
            }
            Event::Input => self.last_input = LastInput::At(Timestamp(self.wall_ms)),
            Event::InputUnavailable => self.last_input = LastInput::Unavailable,
            Event::JitteryInput => self.jitter = Some(0),
            Event::Power(event) => self.power.push(event),
            Event::WallJump(delta_ms) => self.wall_ms += delta_ms,
            Event::Autostart(state) => self.autostart = state,
        }
    }
}

/// Système simulé.
#[derive(Debug, Clone)]
pub struct World {
    state: Arc<Mutex<State>>,
}

impl World {
    /// Monde vide à l'heure murale `start` : aucun processus, rien au premier
    /// plan, aucune action encore, démarrage automatique enregistré, français
    /// et semaine commençant le lundi.
    pub fn new(start: Timestamp) -> World {
        let state = State {
            wall_ms: start.0,
            elapsed: Duration::ZERO,
            scheduled: BTreeMap::new(),
            next_seq: 0,
            processes: BTreeMap::new(),
            foreground: Foreground::Other,
            fullscreen: BTreeMap::new(),
            last_input: LastInput::At(start),
            power: Vec::new(),
            gamepads_enabled: false,
            jitter: None,
            autostart: AutostartState::Enabled,
            regional: RegionalSettings {
                language: "fr-FR".into(),
                first_weekday: Weekday::Monday,
                hour_cycle: HourCycle::H24,
                reduce_motion: false,
            },
        };
        World {
            state: Arc::new(Mutex::new(state)),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Programme `event` à `after` du début du scénario (temps monotone).
    /// Deux événements au même instant s'appliquent dans l'ordre où ils ont
    /// été programmés.
    pub fn at(&mut self, after: Duration, event: Event) -> &mut World {
        let mut state = self.state();
        let seq = state.next_seq;
        state.next_seq += 1;
        state.scheduled.insert((after, seq), event);
        drop(state);
        self
    }

    /// Avance le temps de `by` et applique, dans l'ordre, les événements
    /// programmés jusque-là. Chacun voit l'heure de son propre instant.
    pub fn advance(&mut self, by: Duration) {
        let mut state = self.state();
        let target = state.elapsed + by;
        while let Some(entry) = state.scheduled.first_entry() {
            let (at, _) = *entry.key();
            if at > target {
                break;
            }
            let event = entry.remove();
            let at = at.max(state.elapsed);
            state.move_to(at);
            state.apply(event);
        }
        state.move_to(target);
    }

    /// Applique un événement tout de suite.
    pub fn apply(&mut self, event: Event) {
        self.state().apply(event);
    }

    /// Les manettes sont-elles écoutées en ce moment ?
    pub fn gamepads_enabled(&self) -> bool {
        self.state().gamepads_enabled
    }

    pub fn set_regional(&mut self, regional: RegionalSettings) {
        self.state().regional = regional;
    }

    pub fn clock(&self) -> FakeClock {
        FakeClock(self.clone())
    }

    pub fn processes(&self) -> FakeProcesses {
        FakeProcesses(self.clone())
    }

    pub fn foreground(&self) -> FakeForeground {
        FakeForeground(self.clone())
    }

    pub fn activity(&self) -> FakeActivity {
        FakeActivity(self.clone())
    }

    pub fn power(&self) -> FakePower {
        FakePower(self.clone())
    }

    /// Toutes les sources du monde, prêtes pour un sondage.
    pub fn probe(&self) -> FakeProbe {
        Probe {
            clock: self.clock(),
            processes: self.processes(),
            foreground: self.foreground(),
            activity: self.activity(),
            power: self.power(),
        }
    }

    pub fn autostart(&self) -> FakeAutostart {
        FakeAutostart(self.clone())
    }

    pub fn regional(&self) -> FakeRegional {
        FakeRegional(self.clone())
    }
}

#[derive(Debug, Clone)]
pub struct FakeClock(World);

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.state().wall_ms)
    }

    fn monotonic(&self) -> Monotonic {
        Monotonic(self.0.state().elapsed)
    }
}

#[derive(Debug, Clone)]
pub struct FakeProcesses(World);

impl ProcessSource for FakeProcesses {
    fn snapshot(&mut self) -> Vec<ProcessInfo> {
        self.0.state().processes.values().cloned().collect()
    }
}

#[derive(Debug, Clone)]
pub struct FakeForeground(World);

impl ForegroundSource for FakeForeground {
    fn current(&mut self) -> Foreground {
        self.0.state().foreground.clone()
    }

    fn is_fullscreen(&mut self, pid: u32) -> Option<bool> {
        self.0
            .state()
            .fullscreen
            .get(&pid)
            .copied()
            .unwrap_or(Some(false))
    }
}

#[derive(Debug, Clone)]
pub struct FakeActivity(World);

impl ActivitySource for FakeActivity {
    fn last_input(&mut self) -> LastInput {
        let mut state = self.0.state();
        match (state.last_input, &mut state.jitter) {
            (LastInput::At(at), Some(reads)) => {
                *reads += 1;
                // −7, +8, −7, … ms autour de la vraie heure.
                let shake = if *reads % 2 == 0 { 8 } else { -7 };
                LastInput::At(Timestamp(at.0 + shake))
            }
            (last, _) => last,
        }
    }

    fn set_gamepads_enabled(&mut self, enabled: bool) {
        self.0.state().gamepads_enabled = enabled;
    }
}

#[derive(Debug, Clone)]
pub struct FakePower(World);

impl PowerEvents for FakePower {
    fn drain(&mut self) -> Vec<PowerEvent> {
        std::mem::take(&mut self.0.state().power)
    }
}

#[derive(Debug, Clone)]
pub struct FakeAutostart(World);

impl Autostart for FakeAutostart {
    fn register(&self) -> io::Result<()> {
        let mut state = self.0.state();
        // Une désactivation par l'utilisateur ne se défait jamais (FR-016).
        if state.autostart == AutostartState::NotRegistered {
            state.autostart = AutostartState::Enabled;
        }
        Ok(())
    }

    fn state(&self) -> AutostartState {
        self.0.state().autostart
    }
}

#[derive(Debug, Clone)]
pub struct FakeRegional(World);

impl Regional for FakeRegional {
    fn current(&self) -> RegionalSettings {
        self.0.state().regional.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Timestamp = Timestamp(1_765_000_000_000);

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn events_apply_in_order_at_their_own_time() {
        let mut world = World::new(START);
        world
            .at(secs(10), Event::Start(process(1, "/jeux/a")))
            .at(secs(10), Event::Foreground(Foreground::Process(1)))
            .at(secs(20), Event::Input)
            .at(secs(90), Event::Stop(1));
        let (mut processes, mut foreground, mut activity) =
            (world.processes(), world.foreground(), world.activity());

        world.advance(secs(5));
        assert!(processes.snapshot().is_empty());

        world.advance(secs(55));
        let mut expected = process(1, "/jeux/a");
        expected.started_at = Some(Timestamp(START.0 + 10_000));
        assert_eq!(processes.snapshot(), vec![expected]);
        assert_eq!(foreground.current(), Foreground::Process(1));
        // L'action est datée de son instant, pas de la fin de l'avance.
        assert_eq!(
            activity.last_input(),
            LastInput::At(Timestamp(START.0 + 20_000))
        );

        world.advance(secs(60));
        assert!(processes.snapshot().is_empty());
        assert_eq!(foreground.current(), Foreground::Other);
    }

    #[test]
    fn wall_jump_leaves_monotonic_time_alone() {
        let mut world = World::new(START);
        world.at(secs(60), Event::WallJump(-3_600_000));
        let clock = world.clock();
        world.advance(secs(120));
        assert_eq!(clock.now(), Timestamp(START.0 + 120_000 - 3_600_000));
        assert_eq!(clock.monotonic(), Monotonic(secs(120)));
    }

    #[test]
    fn power_events_are_drained_once() {
        let mut world = World::new(START);
        world
            .at(secs(1), Event::Power(PowerEvent::Suspending))
            .at(secs(1), Event::WallJump(7_200_000))
            .at(secs(1), Event::Power(PowerEvent::Resumed));
        let mut power = world.power();
        world.advance(secs(2));
        assert_eq!(
            power.drain(),
            vec![PowerEvent::Suspending, PowerEvent::Resumed]
        );
        assert!(power.drain().is_empty());
    }

    #[test]
    fn user_disabled_autostart_stays_disabled() {
        let mut world = World::new(START);
        let autostart = world.autostart();
        world.apply(Event::Autostart(AutostartState::DisabledByUser));
        autostart.register().unwrap();
        assert_eq!(autostart.state(), AutostartState::DisabledByUser);
        world.apply(Event::Autostart(AutostartState::NotRegistered));
        autostart.register().unwrap();
        assert_eq!(autostart.state(), AutostartState::Enabled);
    }

    #[test]
    fn gamepad_listening_is_observable() {
        let world = World::new(START);
        let mut activity = world.activity();
        assert!(!world.gamepads_enabled());
        activity.set_gamepads_enabled(true);
        assert!(world.gamepads_enabled());
    }
}
