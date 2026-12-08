use std::time::Duration;

use tdj_core::clock::Timestamp;
use tdj_core::platform::{AutostartState, Foreground};
use tdj_core::testing::{
    Event, FakeActivity, FakeAutostart, FakeClock, FakeForeground, FakePower, FakeProcesses, World,
    process,
};

use super::*;

/// 2025-12-06 06:26:40 UTC.
const START: Timestamp = Timestamp(1_765_000_000_000);

type TestAgent =
    Agent<FakeClock, FakeProcesses, FakeForeground, FakeActivity, FakePower, FakeAutostart>;

fn agent_in(dir: &tempfile::TempDir, world: &World) -> TestAgent {
    let probe = Probe {
        clock: world.clock(),
        processes: world.processes(),
        foreground: world.foreground(),
        activity: world.activity(),
        power: world.power(),
    };
    let store = Store::open(&dir.path().join("t.db")).unwrap();
    Agent::start(probe, world.autostart(), store, Vec::new(), TimeZone::UTC).unwrap()
}

fn setup() -> (tempfile::TempDir, World, TestAgent) {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let agent = agent_in(&dir, &world);
    (dir, world, agent)
}

/// Fait jouer `seconds` : une action à chaque sondage, et `check` après chacun.
fn play(agent: &mut TestAgent, world: &mut World, seconds: u64, mut check: impl FnMut(&TestAgent)) {
    let mut elapsed = Duration::ZERO;
    while elapsed < Duration::from_secs(seconds) {
        world.apply(Event::Input);
        let tick = agent.tick();
        check(agent);
        world.advance(tick.next);
        elapsed += tick.next;
    }
}

fn start_games(world: &mut World) {
    world
        .at(
            Duration::ZERO,
            Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(
            Duration::ZERO,
            Event::Start(process(2, "C:/Jeux/Stardew/Stardew Valley.exe")),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
}

fn name(live: &Live) -> Option<&str> {
    live.current.as_ref().map(|c| c.name.as_str())
}

#[test]
fn current_is_the_foreground_game_else_the_most_played() {
    let (_dir, mut world, mut agent) = setup();
    start_games(&mut world);
    world.advance(Duration::ZERO);

    play(&mut agent, &mut world, 120, |_| {});
    assert_eq!(name(&agent.live()), Some("Hades"));

    world.apply(Event::Foreground(Foreground::Process(2)));
    play(&mut agent, &mut world, 60, |_| {});
    let live = agent.live();
    assert_eq!(name(&live), Some("Stardew Valley"));
    let current = live.current.unwrap();
    assert_eq!(current.session_started_at, START.0);
    assert!(
        (50_000..=60_000).contains(&current.active_ms),
        "{current:?}"
    );

    // Plus aucun jeu au premier plan : celui qu'on a le plus joué.
    world.apply(Event::Foreground(Foreground::Other));
    play(&mut agent, &mut world, 10, |_| {});
    assert_eq!(name(&agent.live()), Some("Hades"));
}

#[test]
fn today_adds_only_what_was_not_written_yet() {
    let (_dir, mut world, mut agent) = setup();
    world
        .at(
            Duration::ZERO,
            Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
    let mut checkpoints = 0;
    // Un seul jeu aujourd'hui : le total est sa session, avant comme après
    // chaque point de contrôle.
    play(&mut agent, &mut world, 200, |agent| {
        let live = agent.live();
        if let Some(current) = &live.current {
            assert_eq!(live.today_active_ms, current.active_ms);
        }
        checkpoints += i32::from(agent.open.values().any(|o| o.written_active_ms > 0));
    });
    assert!(checkpoints > 0);

    world.at(Duration::ZERO, Event::Stop(1));
    world.advance(Duration::ZERO);
    agent.tick();
    let live = agent.live();
    assert!(live.current.is_none());
    let written: i64 = agent
        .store
        .connection()
        .query_row("SELECT active_ms FROM session", [], |r| r.get(0))
        .unwrap();
    assert!(written > 150_000, "{written}");
    assert_eq!(live.today_active_ms, written);
}

#[test]
fn an_unrecognized_program_is_counted_aside() {
    let (_dir, mut world, mut agent) = setup();
    let mut wine = process(1, "C:/Jeux/Inconnu/inconnu.exe");
    wine.runs_under_wine = true;
    world
        .at(Duration::ZERO, Event::Start(wine))
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 90, |_| {});
    let live = agent.live();
    assert_eq!(live.current, None);
    assert_eq!(live.today_active_ms, 0);
    assert_eq!(live.unrecognized_pending, 1);
    assert!(agent.tracker.is_tracking());
}

#[test]
fn stop_closes_sessions_on_their_real_measure() {
    let (_dir, mut world, mut agent) = setup();
    start_games(&mut world);
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 100, |_| {});
    let before = agent.live().current.unwrap().active_ms;
    agent.stop();
    let rows: Vec<(i64, bool)> = {
        let mut statement = agent
            .store
            .connection()
            .prepare("SELECT active_ms, is_open FROM session ORDER BY id")
            .unwrap();
        statement
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, open)| !open));
    // Le dernier point de contrôle date de plus d'une demi-minute : la
    // clôture écrit mieux que lui.
    assert_eq!(rows[0].0, before);
    assert!(rows[0].0 > 60_000);
    assert!(!world.gamepads_enabled());
}

#[test]
fn autostart_is_registered_once_and_never_redone() {
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(START);
    world.apply(Event::Autostart(AutostartState::NotRegistered));
    let agent = agent_in(&dir, &world);
    assert_eq!(agent.live().autostart, AutostartState::Enabled);
    drop(agent);

    // L'utilisateur le désactive depuis l'OS : un nouveau lancement n'y touche pas.
    world.apply(Event::Autostart(AutostartState::NotRegistered));
    let again = agent_in(&dir, &world);
    assert_eq!(again.live().autostart, AutostartState::NotRegistered);
}

#[test]
fn precision_follows_what_could_be_observed() {
    let (_dir, mut world, mut agent) = setup();
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Full);
    world.apply(Event::InputUnavailable);
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Degraded);
    world.apply(Event::Input);
    world.apply(Event::Foreground(Foreground::Unknown));
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Degraded);
    world.apply(Event::Foreground(Foreground::Other));
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Full);
}

#[test]
fn a_program_fullscreen_long_enough_becomes_unrecognized() {
    let (_dir, mut world, mut agent) = setup();
    world
        .at(Duration::ZERO, Event::Start(process(1, "/opt/outil/outil")))
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)))
        .at(Duration::ZERO, Event::Fullscreen(1, Some(true)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 100, |_| {});
    // Moins de deux minutes : rien n'est écrit, rien n'est suivi.
    assert_eq!(agent.live().unrecognized_pending, 0);
    assert!(!agent.tracker.is_tracking());
    play(&mut agent, &mut world, 60, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 1);
    assert!(agent.tracker.is_tracking());
}
