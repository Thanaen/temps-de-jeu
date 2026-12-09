//! Scénarios du moteur de suivi (T017) : un par règle de la spec.
//!
//! Chaque scénario programme un [`World`], le sonde au rythme que le
//! [`Tracker`] demande, et lit les sessions qui en sortent.

use std::time::Duration;

use jiff::tz::TimeZone;
use tdj_core::clock::{Clock, Timestamp};
use tdj_core::model::Precision;
use tdj_core::platform::{Foreground, PowerEvent, ProcessInfo};
use tdj_core::testing::{Event, FakeProbe, World, process};
use tdj_core::tracker::{CHECKPOINT_EVERY, Measure, POLL_ACTIVE, POLL_IDLE, Tracker, TrackerEvent};

/// Samedi 6 décembre 2025, 12:00 UTC.
const T0: Timestamp = Timestamp(1_765_022_400_000);

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn at(start: Timestamp, s: i64) -> Timestamp {
    Timestamp(start.0 + s * 1000)
}

/// Une session telle que l'agent l'écrirait en base.
#[derive(Debug, Clone)]
struct Recorded {
    key: String,
    started_at: Timestamp,
    local_date: String,
    utc_offset_min: i32,
    precision: Precision,
    last: Option<Measure>,
    closed: bool,
    checkpoints: usize,
}

impl Recorded {
    fn measure(&self) -> Measure {
        self.last.expect("session sans mesure")
    }

    fn active(&self) -> Duration {
        Duration::from_millis(u64::try_from(self.measure().active_ms).unwrap())
    }

    fn launched(&self) -> Duration {
        Duration::from_millis(u64::try_from(self.measure().launched_ms).unwrap())
    }
}

struct Run {
    world: World,
    tracker: Tracker,
    probe: FakeProbe,
    elapsed: Duration,
    events: Vec<TrackerEvent>,
    polls: Vec<Duration>,
}

impl Run {
    fn new(start: Timestamp) -> Run {
        Run::with_tz(start, TimeZone::UTC)
    }

    fn with_tz(start: Timestamp, tz: TimeZone) -> Run {
        let world = World::new(start);
        let probe = world.probe();
        Run {
            world,
            tracker: Tracker::new(tz),
            probe,
            elapsed: Duration::ZERO,
            events: Vec::new(),
            polls: Vec::new(),
        }
    }

    fn on(&mut self, s: u64, event: Event) -> &mut Run {
        self.world.at(secs(s), event);
        self
    }

    /// Une action toutes les `every` secondes, de `from` à `to` inclus.
    fn inputs(&mut self, from: u64, to: u64, every: u64) -> &mut Run {
        for s in (from..=to).step_by(usize::try_from(every).unwrap()) {
            self.world.at(secs(s), Event::Input);
        }
        self
    }

    /// Lance l'exécutable `name` sous `pid` à `s` secondes.
    fn game(&mut self, s: u64, pid: u32, name: &str) -> &mut Run {
        self.on(
            s,
            Event::Start(process(pid, &format!("C:/Jeux/{name}.exe"))),
        )
    }

    fn step(&mut self) {
        let (_, events) = self.probe.step(&mut self.tracker, classify);
        self.polls.push(self.elapsed);
        self.events.extend(events);
    }

    /// Sonde à `elapsed` puis à chaque intervalle demandé, jusqu'à `end`.
    fn until(&mut self, end: u64) -> &mut Run {
        let end = secs(end);
        if self.polls.is_empty() {
            self.world.advance(Duration::ZERO);
            self.step();
        }
        loop {
            let next = self.tracker.poll_interval();
            if self.elapsed + next > end {
                break;
            }
            self.world.advance(next);
            self.elapsed += next;
            self.step();
        }
        self
    }

    /// Le temps passe sans aucun sondage (agent endormi avec la machine),
    /// puis l'agent sonde dès son réveil.
    fn unpolled(&mut self, by: Duration) -> &mut Run {
        self.world.advance(by);
        self.elapsed += by;
        self.step();
        self
    }

    fn sessions(&self) -> Vec<Recorded> {
        let mut sessions: Vec<Recorded> = Vec::new();
        for event in &self.events {
            match event {
                TrackerEvent::Opened {
                    key,
                    started_at,
                    local_date,
                    utc_offset_min,
                    precision,
                } => sessions.push(Recorded {
                    key: key.clone(),
                    started_at: *started_at,
                    local_date: local_date.clone(),
                    utc_offset_min: *utc_offset_min,
                    precision: *precision,
                    last: None,
                    closed: false,
                    checkpoints: 0,
                }),
                TrackerEvent::Checkpoint { key, measure }
                | TrackerEvent::Closed { key, measure } => {
                    let open = sessions
                        .iter_mut()
                        .rev()
                        .find(|s| &s.key == key && !s.closed)
                        .expect("mesure d'une session jamais ouverte");
                    open.last = Some(*measure);
                    open.precision = measure.precision;
                    match event {
                        TrackerEvent::Closed { .. } => open.closed = true,
                        _ => open.checkpoints += 1,
                    }
                }
            }
        }
        sessions
    }

    fn only(&self, key: &str) -> Recorded {
        let found: Vec<Recorded> = self
            .sessions()
            .into_iter()
            .filter(|s| s.key == key)
            .collect();
        assert_eq!(found.len(), 1, "une seule session de {key} : {found:?}");
        found.into_iter().next().unwrap()
    }
}

fn classify(info: &ProcessInfo) -> Option<String> {
    Some(info.exe_path.file_stem()?.to_string_lossy().into_owned())
}

#[track_caller]
fn assert_near(actual: Duration, expected: Duration, tolerance: Duration) {
    let gap = actual.abs_diff(expected);
    assert!(
        gap <= tolerance,
        "{actual:?} au lieu de {expected:?} (écart {gap:?} > {tolerance:?})"
    );
}

/// FR-005 : la session commence à la création du processus et se clôt moins
/// de 30 secondes après sa fin.
#[test]
fn session_opens_at_process_creation_and_closes_within_30_seconds() {
    let mut run = Run::new(T0);
    run.game(3, 7, "Hades")
        .on(3, Event::Foreground(Foreground::Process(7)))
        .inputs(3, 600, 20)
        .on(603, Event::Stop(7))
        .until(700);

    let session = run.only("Hades");
    assert!(session.closed);
    assert_eq!(session.started_at, at(T0, 3));
    let ended = session.measure().ended_at;
    assert!(
        ended >= at(T0, 603) && ended <= at(T0, 633),
        "fin à {ended:?}"
    );
    assert_eq!(
        session.measure().launched_ms,
        ended.0 - session.started_at.0,
        "le temps lancé couvre tout l'intervalle"
    );
}

/// FR-005 : un jeu déjà lancé quand l'agent démarre n'est compté qu'à partir
/// du premier sondage.
#[test]
fn game_running_before_the_agent_starts_at_the_first_poll() {
    let mut run = Run::new(T0);
    let mut earlier = process(7, "C:/Jeux/Hades.exe");
    earlier.started_at = Some(at(T0, -3600));
    run.on(0, Event::Start(earlier)).until(30);

    let session = run.only("Hades");
    assert_eq!(session.started_at, T0);
    assert!(!session.closed);
}

/// FR-006 : une session de moins d'une minute est gardée.
#[test]
fn session_under_one_minute_is_kept() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 40, 5)
        .on(40, Event::Stop(7))
        .until(120);

    let session = run.only("Hades");
    assert!(session.closed);
    assert_eq!(session.launched(), secs(40));
    assert_near(session.active(), secs(40), POLL_ACTIVE);
}

/// FR-050 : après plus de 5 minutes sans action, le temps actif s'arrête à
/// la dernière action, et la pause n'est pas comptée.
#[test]
fn inactivity_over_five_minutes_stops_active_time_at_last_action() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 120, 60)
        // Vingt minutes sans toucher à rien, puis on reprend.
        .inputs(1200, 1440, 60)
        .on(1500, Event::Stop(7))
        .until(1600);

    let session = run.only("Hades");
    assert_eq!(session.launched(), secs(1500));
    // 0 → 2 min, puis 20 min → 25 min (fermé une minute après la dernière
    // action : le joueur jouait jusqu'à la fermeture).
    assert_near(session.active(), secs(120 + 300), POLL_ACTIVE);
}

/// FR-050 sur un système qui ne donne qu'une durée d'inactivité : l'heure
/// de la dernière action tremble d'un sondage à l'autre sans que personne ne
/// touche à rien, et l'inactivité doit quand même se voir.
#[test]
fn a_trembling_last_action_is_not_a_new_action() {
    let mut run = Run::new(T0);
    run.on(0, Event::JitteryInput)
        .game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .on(0, Event::Input)
        .on(1200, Event::Stop(7))
        .until(1300);

    assert_near(run.only("Hades").active(), Duration::ZERO, POLL_ACTIVE);
}

/// FR-050 : une pause de moins de 5 minutes reste du temps actif (lecture,
/// cinématique).
#[test]
fn pause_under_five_minutes_stays_active() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .on(0, Event::Input)
        .on(240, Event::Input)
        .on(480, Event::Input)
        .on(600, Event::Stop(7))
        .until(700);

    assert_near(run.only("Hades").active(), secs(600), POLL_ACTIVE);
}

/// FR-050 : un jeu fermé longtemps après la dernière action ne compte pas la
/// fin de l'attente.
#[test]
fn game_closed_long_after_last_action_ends_active_time_there() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 300, 30)
        .on(1200, Event::Stop(7))
        .until(1300);

    let session = run.only("Hades");
    assert_eq!(session.launched(), secs(1200));
    assert_near(session.active(), secs(300), POLL_ACTIVE);
}

/// FR-051 : une action à la manette compte, et les manettes ne sont
/// écoutées que pendant une session.
#[test]
fn gamepads_are_heard_only_during_a_session() {
    let mut run = Run::new(T0);
    run.until(30);
    assert!(!run.world.gamepads_enabled());

    // Les actions à la manette arrivent comme les autres (ActivitySource).
    run.game(30, 7, "Celeste")
        .on(30, Event::Foreground(Foreground::Process(7)))
        .inputs(30, 330, 10)
        .until(200);
    assert!(run.world.gamepads_enabled());

    run.on(330, Event::Stop(7)).until(400);
    assert!(!run.world.gamepads_enabled());
    assert_near(run.only("Celeste").active(), secs(300), POLL_ACTIVE);
}

/// FR-052 : deux jeux ouverts, seul celui au premier plan accumule du temps
/// actif ; les deux accumulent du temps lancé.
#[test]
fn only_the_foreground_game_accrues_active_time() {
    let mut run = Run::new(T0);
    run.game(0, 1, "Hades")
        .game(0, 2, "Balatro")
        .on(0, Event::Foreground(Foreground::Process(1)))
        .on(600, Event::Foreground(Foreground::Process(2)))
        // Dix minutes sur le bureau : aucun des deux n'est au premier plan.
        .on(900, Event::Foreground(Foreground::Other))
        .on(1500, Event::Foreground(Foreground::Process(2)))
        .inputs(0, 1800, 30)
        .on(1800, Event::Stop(1))
        .on(1800, Event::Stop(2))
        .until(1900);

    let hades = run.only("Hades");
    let balatro = run.only("Balatro");
    assert_eq!(hades.launched(), secs(1800));
    assert_eq!(balatro.launched(), secs(1800));
    assert_near(hades.active(), secs(600), POLL_ACTIVE);
    assert_near(balatro.active(), secs(300 + 300), POLL_ACTIVE);
    assert!(hades.active() + balatro.active() <= secs(1800));
}

/// FR-053 : la veille annoncée par le système clôt la session au dernier
/// sondage d'avant ; le jeu encore ouvert au réveil ouvre une autre session.
#[test]
fn announced_sleep_closes_and_wake_reopens() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 600, 30)
        .on(602, Event::Power(PowerEvent::Suspending))
        // Une heure de veille : l'heure murale saute, pas l'horloge monotone.
        .on(602, Event::WallJump(3_600_000))
        .on(602, Event::Power(PowerEvent::Resumed))
        .inputs(610, 900, 30)
        .until(900);

    assert_sleep_split(&run);
}

/// FR-053 (research.md R9) : sans annonce, un saut de l'heure murale suffit.
#[test]
fn wall_clock_jump_alone_is_detected_as_sleep() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 600, 30)
        .on(602, Event::WallJump(3_600_000))
        .inputs(610, 900, 30)
        .until(900);

    assert_sleep_split(&run);
}

#[track_caller]
fn assert_sleep_split(run: &Run) {
    let sessions = run.sessions();
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    let (before, after) = (&sessions[0], &sessions[1]);
    assert!(before.closed);
    assert_eq!(before.measure().ended_at, at(T0, 600));
    assert_eq!(before.launched(), secs(600));
    assert_near(before.active(), secs(600), POLL_ACTIVE);
    assert!(!after.closed);
    assert_eq!(after.started_at, at(T0, 605 + 3600));
    assert!(after.launched() <= secs(300));
}

/// FR-053 : une machine dont l'horloge monotone avance pendant la veille
/// (Windows) est détectée par l'intervalle manqué.
#[test]
fn missed_polls_are_detected_as_sleep() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 600, 30)
        .until(600)
        .unpolled(secs(3600))
        .until(4500);

    let sessions = run.sessions();
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    assert_eq!(sessions[0].measure().ended_at, at(T0, 600));
    assert_eq!(sessions[0].launched(), secs(600));
    assert_eq!(sessions[1].started_at, at(T0, 4200));
}

/// FR-054 : une session qui passe minuit appartient au jour de son début.
#[test]
fn session_across_midnight_belongs_to_its_start_day() {
    let paris = TimeZone::get("Europe/Paris").unwrap();
    // Samedi 6 décembre 2025, 23:30 à Paris (UTC+1).
    let start = Timestamp(
        "2025-12-06T23:30:00+01:00"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_millisecond(),
    );
    let mut run = Run::with_tz(start, paris);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 3600, 60)
        .on(3600, Event::Stop(7))
        .until(3700);

    let session = run.only("Hades");
    assert_eq!(session.local_date, "2025-12-06");
    assert_eq!(session.utc_offset_min, 60);
    assert_eq!(session.launched(), secs(3600));
}

/// FR-054 : le passage à l'heure d'été ne change pas les durées ; le décalage
/// enregistré est celui du début.
#[test]
fn daylight_saving_change_keeps_real_durations() {
    let paris = TimeZone::get("Europe/Paris").unwrap();
    // Dimanche 29 mars 2026, 01:30 à Paris : à 02:00 il sera 03:00.
    let start = Timestamp(
        "2026-03-29T01:30:00+01:00"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_millisecond(),
    );
    let mut run = Run::with_tz(start, paris);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 3600, 60)
        .on(3600, Event::Stop(7))
        // Un autre jeu lancé après le changement d'heure.
        .game(3700, 8, "Balatro")
        .until(3800);

    let before = run.only("Hades");
    assert_eq!(before.local_date, "2026-03-29");
    assert_eq!(before.utc_offset_min, 60);
    assert_eq!(before.launched(), secs(3600), "une heure réelle, pas deux");
    assert_near(before.active(), secs(3600), POLL_ACTIVE);

    let after = run.only("Balatro");
    assert_eq!(after.local_date, "2026-03-29");
    assert_eq!(after.utc_offset_min, 120);
}

/// FR-056 : sans premier plan connu, le temps est compté et la mesure dite
/// dégradée.
#[test]
fn unknown_foreground_counts_and_degrades() {
    let mut run = Run::new(T0);
    run.on(0, Event::Foreground(Foreground::Unknown))
        .game(0, 7, "Hades")
        .inputs(0, 600, 30)
        .on(600, Event::Stop(7))
        .until(700);

    let session = run.only("Hades");
    assert_eq!(session.precision, Precision::Degraded);
    assert_near(session.active(), secs(600), POLL_ACTIVE);
}

/// Wayland (research.md R5) : une fenêtre Wayland native a le focus. Le jeu
/// XWayland sait qu'il ne l'a pas ; le jeu Wayland natif est compté, en
/// mesure dégradée.
#[test]
fn a_native_wayland_window_only_degrades_native_wayland_games() {
    let mut run = Run::new(T0);
    let native_window = Event::Foreground(Foreground::NativeWayland {
        xwayland_clients: vec![1],
    });
    run.game(0, 1, "Hades")
        .game(0, 2, "Balatro")
        .on(0, Event::Foreground(Foreground::Process(1)))
        .on(300, native_window)
        .inputs(0, 600, 30)
        .on(600, Event::Stop(1))
        .on(600, Event::Stop(2))
        .until(700);

    let xwayland = run.only("Hades");
    assert_eq!(xwayland.precision, Precision::Full);
    assert_near(xwayland.active(), secs(300), POLL_ACTIVE);
    let native = run.only("Balatro");
    assert_eq!(native.precision, Precision::Degraded);
    assert_near(native.active(), secs(300), POLL_ACTIVE);
}

/// Un jeu XWayland lancé depuis une fenêtre Wayland native n'est client de
/// XWayland qu'une fois sa fenêtre ouverte : la session reste en pleine
/// précision (research.md R5).
#[test]
fn an_xwayland_game_is_not_degraded_before_its_window_opens() {
    let mut run = Run::new(T0);
    run.on(
        0,
        Event::Foreground(Foreground::NativeWayland {
            xwayland_clients: Vec::new(),
        }),
    )
    .game(0, 7, "Hades")
    // Le jeu a fait démarrer XWayland ; Mutter ne publie la fenêtre active
    // qu'au premier focus X : aucun client n'est sûr d'être derrière.
    .on(
        10,
        Event::Foreground(Foreground::NativeWayland {
            xwayland_clients: Vec::new(),
        }),
    )
    .on(20, Event::Foreground(Foreground::Process(7)))
    .inputs(0, 600, 30)
    .on(600, Event::Stop(7))
    .until(700);

    let session = run.only("Hades");
    assert_eq!(session.precision, Precision::Full);
    assert_near(session.active(), secs(600), POLL_ACTIVE);
}

/// FR-056 : un premier plan devenu illisible (serveur X perdu) dégrade la
/// session, même si le jeu a déjà été vu au premier plan.
#[test]
fn a_lost_foreground_degrades_even_after_the_game_was_seen() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .on(60, Event::Foreground(Foreground::Unknown))
        .inputs(0, 600, 30)
        .on(600, Event::Stop(7))
        .until(700);

    let session = run.only("Hades");
    assert_eq!(session.precision, Precision::Degraded);
    assert_near(session.active(), secs(600), POLL_ACTIVE);
}

/// FR-056 : sans mesure de l'activité, tout le premier plan compte et la
/// mesure est dégradée, même si l'activité redevient lisible.
#[test]
fn unavailable_input_counts_foreground_and_degrades() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .on(0, Event::InputUnavailable)
        .on(300, Event::Foreground(Foreground::Other))
        .on(600, Event::Stop(7))
        .until(700);

    let session = run.only("Hades");
    assert_eq!(session.precision, Precision::Degraded);
    assert_eq!(session.launched(), secs(600));
    assert_near(session.active(), secs(300), POLL_ACTIVE);
}

/// Un suivi complet reste en pleine précision.
#[test]
fn full_tracking_keeps_full_precision() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 300, 30)
        .on(300, Event::Stop(7))
        .until(400);

    assert_eq!(run.only("Hades").precision, Precision::Full);
}

/// T019 : 10 s de sondage sans jeu, 5 s pendant un jeu.
#[test]
fn poll_interval_adapts_to_open_sessions() {
    let mut run = Run::new(T0);
    run.game(60, 7, "Hades").on(300, Event::Stop(7)).until(400);

    let gaps: Vec<(Duration, Duration)> = run
        .polls
        .windows(2)
        .map(|pair| (pair[0], pair[1] - pair[0]))
        .collect();
    for (from, gap) in gaps {
        let expected = if from >= secs(60) && from < secs(300) {
            POLL_ACTIVE
        } else {
            POLL_IDLE
        };
        assert_eq!(gap, expected, "sondage après {from:?}");
    }
}

/// FR-007 : un point de contrôle par minute garde la session en base au cas
/// où l'ordinateur s'arrêterait net.
#[test]
fn checkpoint_every_minute() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 600, 30)
        .until(600);

    let session = run.only("Hades");
    assert!(!session.closed);
    let expected = 600 / CHECKPOINT_EVERY.as_secs();
    assert_eq!(session.checkpoints, usize::try_from(expected).unwrap());
    assert_eq!(session.measure().ended_at, at(T0, 600));
    assert_eq!(session.launched(), secs(600));

    let mut measures = run.events.iter().filter_map(|event| match event {
        TrackerEvent::Checkpoint { measure, .. } => Some(*measure),
        _ => None,
    });
    let first = measures.next().unwrap();
    assert!(measures.all(|m| m.launched_ms > first.launched_ms));
}

/// Une horloge remise en arrière n'est ni une veille ni une longue pause.
#[test]
fn clock_set_back_keeps_the_session_going() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .on(302, Event::WallJump(-3_600_000))
        .inputs(0, 1200, 30)
        .on(1200, Event::Stop(7))
        .until(1300);

    let session = run.only("Hades");
    assert_eq!(session.launched(), secs(1200));
    assert_near(session.active(), secs(1200), POLL_ACTIVE);
}

/// Une horloge remise en arrière ne rend pas récente une action d'avant :
/// sans nouvelle action, le temps actif s'arrête toujours à la dernière.
#[test]
fn clock_set_back_without_input_still_stops_at_last_action() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 300, 30)
        .on(302, Event::WallJump(-3_600_000))
        .on(1200, Event::Stop(7))
        .until(1300);

    let session = run.only("Hades");
    assert_eq!(session.launched(), secs(1200));
    assert_near(session.active(), secs(300), POLL_ACTIVE);
}

/// FR-053 : un sondage qui lit l'annonce de veille avant l'endormissement
/// clôt la session à cet instant et n'en rouvre pas une vide.
#[test]
fn sleep_announced_before_the_machine_sleeps() {
    let mut run = Run::new(T0);
    run.game(0, 7, "Hades")
        .on(0, Event::Foreground(Foreground::Process(7)))
        .inputs(0, 600, 30)
        .on(602, Event::Power(PowerEvent::Suspending))
        // Le sondage de 605 passe, puis la machine s'endort une heure.
        .on(607, Event::WallJump(3_600_000))
        .on(607, Event::Power(PowerEvent::Resumed))
        .inputs(610, 900, 30)
        .until(900);

    let sessions = run.sessions();
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    let (before, after) = (&sessions[0], &sessions[1]);
    assert_eq!(before.measure().ended_at, at(T0, 605));
    assert_eq!(before.launched(), secs(605));
    assert_near(before.active(), secs(605), POLL_ACTIVE);
    // Sans session ouverte, le sondage repasse à 10 s : 605, puis 615.
    assert_eq!(after.started_at, at(T0, 615 + 3600));
    assert!(after.launched() > Duration::ZERO);
}

/// FR-050 : au démarrage de l'agent, une action d'avant son lancement garde
/// son âge réel : un joueur absent depuis une heure n'est pas actif.
#[test]
fn input_from_before_the_agent_started_keeps_its_age() {
    let mut run = Run::new(T0);
    let mut earlier = process(7, "C:/Jeux/Hades.exe");
    earlier.started_at = Some(at(T0, -7200));
    run.on(0, Event::Start(earlier))
        .on(0, Event::Foreground(Foreground::Process(7)))
        // Dernière action une heure avant le démarrage de l'agent.
        .on(0, Event::WallJump(3_600_000))
        .on(240, Event::Stop(7))
        .until(300);

    let session = run.only("Hades");
    assert_eq!(session.launched(), secs(240));
    assert_eq!(session.active(), Duration::ZERO);
}

/// L'agent lit la mesure d'une session ouverte pour l'état en direct : c'est
/// celle que le prochain point de contrôle écrit.
#[test]
fn measure_of_an_open_session_is_what_the_checkpoint_writes() {
    let mut world = World::new(T0);
    world
        .at(secs(0), Event::Start(process(7, "C:/Jeux/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(7)));
    let mut probe = world.probe();
    let mut tracker = Tracker::new(TimeZone::UTC);
    assert_eq!(tracker.measure("Hades", T0), None);

    let mut checkpoint = None;
    for _ in 0..20 {
        world.apply(Event::Input);
        world.advance(secs(5));
        let (_, events) = probe.step(&mut tracker, classify);
        checkpoint = events.into_iter().find_map(|event| match event {
            TrackerEvent::Checkpoint { measure, .. } => Some(measure),
            _ => None,
        });
        if checkpoint.is_some() {
            break;
        }
    }
    let written = checkpoint.expect("un point de contrôle en 100 s");
    assert_eq!(tracker.measure("Hades", written.ended_at), Some(written));
    assert_eq!(tracker.measure("Autre", written.ended_at), None);
}

/// Quitter clôt chaque session sur sa vraie mesure, premier plan en attente
/// compris tant que la dernière action est récente, sans passer par un
/// sondage où le programme a disparu.
#[test]
fn close_all_ends_every_session_on_its_real_measure() {
    let mut world = World::new(T0);
    world
        .at(secs(0), Event::Start(process(7, "C:/Jeux/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(7)));
    let mut probe = world.probe();
    let mut tracker = Tracker::new(TimeZone::UTC);
    world.apply(Event::Input);
    for _ in 0..4 {
        world.advance(secs(5));
        probe.step(&mut tracker, classify);
    }
    let (wall, mono) = (probe.clock.now(), probe.clock.monotonic());
    let open = tracker.measure("Hades", wall).unwrap();

    let events = tracker.close_all(wall, mono);
    let [TrackerEvent::Closed { key, measure }] = events.as_slice() else {
        panic!("une clôture attendue : {events:?}");
    };
    assert_eq!(key, "Hades");
    assert_eq!(*measure, open);
    assert!(measure.active_ms >= 15_000, "{measure:?}");
    assert!(!tracker.is_tracking());
    assert!(tracker.close_all(wall, mono).is_empty());
}

#[test]
fn close_all_drops_the_pending_time_after_a_long_pause() {
    let mut world = World::new(T0);
    world
        .at(secs(0), Event::Start(process(7, "C:/Jeux/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(7)))
        .at(secs(1), Event::Input);
    let mut probe = world.probe();
    let mut tracker = Tracker::new(TimeZone::UTC);
    for _ in 0..80 {
        world.advance(secs(5));
        probe.step(&mut tracker, classify);
    }
    let (wall, mono) = (probe.clock.now(), probe.clock.monotonic());
    let closed = tracker.close_all(wall, mono);
    let [TrackerEvent::Closed { measure, .. }] = closed.as_slice() else {
        panic!("une clôture attendue");
    };
    // 400 s sans action : le temps actif s'est arrêté à la dernière action.
    assert!(measure.active_ms <= 6_000, "{measure:?}");
    assert!(measure.launched_ms >= 390_000);
}

/// Quitter 4 s après un sondage : ces 4 s comptent, comme au sondage suivant.
#[test]
fn close_all_counts_the_time_since_the_last_poll() {
    let mut world = World::new(T0);
    world
        .at(secs(0), Event::Start(process(7, "C:/Jeux/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(7)));
    let mut probe = world.probe();
    let mut tracker = Tracker::new(TimeZone::UTC);
    world.apply(Event::Input);
    for _ in 0..4 {
        world.advance(secs(5));
        probe.step(&mut tracker, classify);
    }
    let polled = tracker.measure("Hades", probe.clock.now()).unwrap();
    world.advance(secs(4));

    let events = tracker.close_all(probe.clock.now(), probe.clock.monotonic());
    let [TrackerEvent::Closed { measure, .. }] = events.as_slice() else {
        panic!("une clôture attendue : {events:?}");
    };
    assert_eq!(measure.launched_ms, polled.launched_ms + 4_000);
    assert_eq!(measure.ended_at, probe.clock.now());
}

/// Quitter au réveil, avant le premier sondage : la session s'arrête au
/// dernier sondage d'avant la veille (FR-053), pas au réveil.
#[test]
fn close_all_after_a_sleep_ends_at_the_last_poll() {
    let mut world = World::new(T0);
    world
        .at(secs(0), Event::Start(process(7, "C:/Jeux/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(7)));
    let mut probe = world.probe();
    let mut tracker = Tracker::new(TimeZone::UTC);
    world.apply(Event::Input);
    for _ in 0..4 {
        world.advance(secs(5));
        probe.step(&mut tracker, classify);
    }
    let before = probe.clock.now();
    let polled = tracker.measure("Hades", before).unwrap();
    world.apply(Event::WallJump(3_600_000));

    let events = tracker.close_all(probe.clock.now(), probe.clock.monotonic());
    let [TrackerEvent::Closed { measure, .. }] = events.as_slice() else {
        panic!("une clôture attendue : {events:?}");
    };
    assert_eq!(*measure, polled);
    assert_eq!(measure.ended_at, before);
}
