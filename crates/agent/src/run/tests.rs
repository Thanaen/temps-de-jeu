use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tdj_core::clock::Timestamp;
use tdj_core::platform::{AutostartState, Foreground};
use tdj_core::testing::{Event, FakeAutostart, FakeProbe, World, process};

use super::*;

/// 2025-12-06 06:26:40 UTC.
pub(super) const START: Timestamp = Timestamp(1_765_000_000_000);

pub(super) type TestAgent<S = FakeAutostart> = Agent<
    tdj_core::testing::FakeClock,
    tdj_core::testing::FakeProcesses,
    tdj_core::testing::FakeForeground,
    tdj_core::testing::FakeActivity,
    tdj_core::testing::FakePower,
    S,
>;

fn agent_with<S: Autostart>(dir: &tempfile::TempDir, world: &World, autostart: S) -> TestAgent<S> {
    agent_full(dir, world, autostart, Vec::new())
}

pub(super) fn agent_full<S: Autostart>(
    dir: &tempfile::TempDir,
    world: &World,
    autostart: S,
    catalogs: Vec<Box<dyn LauncherCatalog>>,
) -> TestAgent<S> {
    let probe: FakeProbe = world.probe();
    let store = Store::open(&dir.path().join("t.db")).unwrap();
    Agent::start(probe, autostart, store, catalogs, TimeZone::UTC).unwrap()
}

fn agent_in(dir: &tempfile::TempDir, world: &World) -> TestAgent {
    agent_with(dir, world, world.autostart())
}

pub(super) fn setup() -> (tempfile::TempDir, World, TestAgent) {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let agent = agent_in(&dir, &world);
    (dir, world, agent)
}

/// Fait jouer `seconds` : une action à chaque sondage, et `check` après chacun.
pub(super) fn play(
    agent: &mut TestAgent,
    world: &mut World,
    seconds: u64,
    mut check: impl FnMut(&TestAgent),
) {
    let mut elapsed = Duration::ZERO;
    while elapsed < Duration::from_secs(seconds) {
        world.apply(Event::Input);
        let tick = agent.tick();
        check(agent);
        world.advance(tick.next);
        elapsed += tick.next;
    }
}

/// Sessions ouvertes dont un point de contrôle a déjà été écrit.
fn checked_rows(agent: &TestAgent) -> i64 {
    agent
        .store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM session WHERE is_open = 1 AND active_ms > 0",
            [],
            |r| r.get(0),
        )
        .unwrap()
}

pub(super) fn start_games(world: &mut World) {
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

pub(super) fn name(live: &Live) -> Option<&str> {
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
        checkpoints = checked_rows(agent);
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
    assert!(world.gamepads_enabled());
}

/// Une mise à jour attend la fin de la partie (FR-038).
#[test]
fn only_a_running_game_is_a_session_to_protect() {
    let (_dir, mut world, mut agent) = setup();
    play(&mut agent, &mut world, 20, |_| {});
    assert!(!agent.in_session());
    start_games(&mut world);
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 60, |_| {});
    assert!(agent.in_session());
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

/// Démarrage automatique qui compte ses inscriptions ; `adapter_works` à
/// faux, l'OS ne le prend jamais (adaptateur absent).
#[derive(Clone)]
struct Spy(Arc<Mutex<SpyState>>);

struct SpyState {
    state: AutostartState,
    registered: u32,
    adapter_works: bool,
}

impl Spy {
    fn new(state: AutostartState, adapter_works: bool) -> Spy {
        Spy(Arc::new(Mutex::new(SpyState {
            state,
            registered: 0,
            adapter_works,
        })))
    }

    fn registered(&self) -> u32 {
        self.0.lock().unwrap().registered
    }

    fn set(&self, state: AutostartState) {
        self.0.lock().unwrap().state = state;
    }
}

impl Autostart for Spy {
    fn register(&self) -> io::Result<()> {
        let mut spy = self.0.lock().unwrap();
        spy.registered += 1;
        if spy.adapter_works && spy.state == AutostartState::NotRegistered {
            spy.state = AutostartState::Enabled;
        }
        Ok(())
    }

    fn state(&self) -> AutostartState {
        self.0.lock().unwrap().state
    }
}

#[test]
fn an_active_autostart_is_rewritten_at_each_start() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let spy = Spy::new(AutostartState::NotRegistered, true);
    drop(agent_with(&dir, &world, spy.clone()));
    assert_eq!(
        (spy.registered(), spy.state()),
        (1, AutostartState::Enabled)
    );
    // L'app a changé de place : l'entrée est réécrite.
    drop(agent_with(&dir, &world, spy.clone()));
    drop(agent_with(&dir, &world, spy.clone()));
    assert_eq!(spy.registered(), 3);
}

#[test]
fn a_disabled_or_deleted_autostart_is_never_redone() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let spy = Spy::new(AutostartState::NotRegistered, true);
    drop(agent_with(&dir, &world, spy.clone()));

    // Désactivé depuis l'OS.
    spy.set(AutostartState::DisabledByUser);
    let agent = agent_with(&dir, &world, spy.clone());
    assert_eq!(agent.live().autostart, AutostartState::DisabledByUser);
    drop(agent);
    // Entrée supprimée à la main après le premier lancement.
    spy.set(AutostartState::NotRegistered);
    let agent = agent_with(&dir, &world, spy.clone());
    assert_eq!(agent.live().autostart, AutostartState::NotRegistered);
    assert_eq!(spy.registered(), 1);
}

/// La désinstallation retire l'entrée et sa marque : réinstallée, l'app se
/// lance de nouveau au démarrage.
#[cfg(windows)]
#[test]
fn a_reinstalled_app_registers_its_autostart_again() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let spy = Spy::new(AutostartState::NotRegistered, true);
    let agent = agent_with(&dir, &world, spy.clone());
    forget_autostart(agent.store());
    drop(agent);
    spy.set(AutostartState::NotRegistered);
    drop(agent_with(&dir, &world, spy.clone()));
    assert_eq!(
        (spy.registered(), spy.state()),
        (2, AutostartState::Enabled)
    );
}

#[test]
fn an_autostart_the_os_did_not_take_is_retried_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let spy = Spy::new(AutostartState::NotRegistered, false);
    drop(agent_with(&dir, &world, spy.clone()));
    drop(agent_with(&dir, &world, spy.clone()));
    assert_eq!(spy.registered(), 2);
}

#[test]
fn a_session_the_store_could_not_open_is_opened_at_the_next_event() {
    let (_dir, mut world, mut agent) = setup();
    world
        .at(
            Duration::ZERO,
            Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
    agent
        .store
        .connection()
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON session
         BEGIN SELECT RAISE(ABORT, 'refusé'); END;",
        )
        .unwrap();
    play(&mut agent, &mut world, 20, |_| {});
    assert_eq!(rows(&agent), []);

    agent
        .store
        .connection()
        .execute_batch("DROP TRIGGER refuse")
        .unwrap();
    // Le point de contrôle suivant ouvre la ligne, au vrai début, puis s'y écrit.
    play(&mut agent, &mut world, 60, |_| {});
    let [(started_at, active_ms, open)] = rows(&agent)[..] else {
        panic!("une session attendue : {:?}", rows(&agent));
    };
    assert_eq!(started_at, START.0);
    assert!(active_ms > 20_000, "{active_ms}");
    assert!(open);

    agent.stop();
    assert!(rows(&agent).iter().all(|&(_, _, open)| !open));
}

/// `(started_at, active_ms, is_open)` des sessions écrites.
pub(super) fn rows(agent: &TestAgent) -> Vec<(i64, i64, bool)> {
    agent
        .store
        .connection()
        .prepare("SELECT started_at, active_ms, is_open FROM session ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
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

    // Wayland : seul un programme sans fenêtre XWayland rend la mesure
    // moins fine (research.md R5).
    world.apply(Event::Foreground(Foreground::NativeWayland {
        xwayland_clients: vec![1],
    }));
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Full);
    world.apply(Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")));
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Full);
    world.apply(Event::Start(process(
        2,
        "C:/Jeux/Stardew/Stardew Valley.exe",
    )));
    agent.tick();
    assert_eq!(agent.live().precision, Precision::Degraded);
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
    assert!(!world.gamepads_enabled());
    play(&mut agent, &mut world, 60, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 1);
    assert!(world.gamepads_enabled());
}

#[test]
fn the_windows_lock_screen_is_never_proposed_even_if_an_older_version_did() {
    const LOCK: &str = r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\LockApp.exe";
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(START);
    {
        // Ce qu'une version d'avant #109 a laissé en base.
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let program = store
            .find_or_create_program(
                &tdj_core::identity::program_identity(&process(1, LOCK), |_| false),
                "LockApp",
                None,
            )
            .unwrap();
        store
            .open_session(&NewSession {
                program_id: program.id,
                started_at_ms: START.0 - 60_000,
                local_date: "2025-12-06",
                utc_offset_min: 0,
                detection: tdj_core::model::Detection::Heuristic,
                precision: Precision::Full,
            })
            .unwrap();
    }
    let mut agent = agent_in(&dir, &world);
    assert_eq!(agent.live().unrecognized_pending, 0);
    assert!(program_names(&agent).is_empty());

    world
        .at(Duration::ZERO, Event::Start(process(1, LOCK)))
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)))
        .at(Duration::ZERO, Event::Fullscreen(1, Some(true)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 600, |_| {});
    assert_eq!(agent.live().unrecognized_pending, 0);
    assert!(program_names(&agent).is_empty());
    let sessions: i64 = agent
        .store
        .connection()
        .query_row("SELECT COUNT(*) FROM session", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sessions, 0);
}

/// Steam dont on change le contenu en cours de route.
#[derive(Clone, Default)]
pub(super) struct FakeSteam(pub(super) Arc<Mutex<Vec<tdj_core::launcher::InstalledGame>>>);

impl LauncherCatalog for FakeSteam {
    fn launcher(&self) -> tdj_core::model::Launcher {
        tdj_core::model::Launcher::Steam
    }

    fn installed_games(
        &self,
    ) -> Result<Vec<tdj_core::launcher::InstalledGame>, tdj_launchers::CatalogError> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn prior_playtime(
        &self,
    ) -> Result<Vec<tdj_core::launcher::PriorPlaytime>, tdj_launchers::CatalogError> {
        Ok(Vec::new())
    }
}

/// Un jeu que les catalogues ne connaissaient pas au lancement apparaît
/// comme jeu en cours dès qu'ils le connaissent, sans attendre la fin de la
/// session, et ses minutes déjà écrites rejoignent les totaux.
#[test]
fn a_promoted_program_shows_as_the_current_game() {
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(START);
    let steam = FakeSteam::default();
    let mut agent = agent_full(
        &dir,
        &world,
        world.autostart(),
        vec![Box::new(steam.clone())],
    );
    let mut hades = process(1, "/jeux/steamapps/common/Hades/Hades2");
    hades.steam_app_id = Some(1_145_360);
    hades.runs_under_wine = true;
    world
        .at(Duration::ZERO, Event::Start(hades))
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 120, |_| {});
    let live = agent.live();
    assert_eq!((live.current, live.unrecognized_pending), (None, 1));

    steam
        .0
        .lock()
        .unwrap()
        .push(tdj_core::launcher::InstalledGame {
            launcher: tdj_core::model::Launcher::Steam,
            external_id: "1145360".into(),
            name: "Hades".into(),
            install_dirs: vec!["/jeux/steamapps/common/Hades".into()],
            executables: Vec::new(),
        });
    play(&mut agent, &mut world, 15 * 60, |_| {});
    let live = agent.live();
    assert_eq!(name(&live), Some("Hades"));
    assert_eq!(live.unrecognized_pending, 0);
    assert!(live.today_active_ms > 120_000, "{live:?}");
    let origin: Option<i64> = agent
        .store
        .connection()
        .query_row("SELECT origin_game_id FROM session", [], |r| r.get(0))
        .unwrap();
    assert!(origin.is_some());
}

/// Le premier démarrage fait l'import du temps des launchers (FR-032), même
/// quand aucun n'en connaît : il ne sera plus refait (le détail est testé
/// dans `import`).
#[test]
fn the_first_start_marks_the_import_done() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::new(START);
    let agent = agent_full(
        &dir,
        &world,
        world.autostart(),
        vec![Box::new(FakeSteam::default())],
    );
    assert!(agent.store.prior_time_imported().unwrap());
}

/// Programmes écrits en base, par nom.
fn program_names(agent: &TestAgent) -> Vec<String> {
    agent
        .store
        .connection()
        .prepare("SELECT display_name FROM program ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Un jeu dont deux exécutables tournent ensemble n'a qu'une session, qui
/// dure tant que l'un d'eux tourne (FR-003). Son gestionnaire de plantage
/// n'est même pas un programme suivi.
#[test]
fn two_programs_of_one_game_share_one_session_and_its_crash_handler_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(START);
    let steam = FakeSteam::default();
    steam
        .0
        .lock()
        .unwrap()
        .push(tdj_core::launcher::InstalledGame {
            launcher: tdj_core::model::Launcher::Steam,
            external_id: "4000".into(),
            name: "Prototype Lumen".into(),
            install_dirs: vec!["C:/Steam/steamapps/common/Lumen".into()],
            executables: Vec::new(),
        });
    let mut agent = agent_full(
        &dir,
        &world,
        world.autostart(),
        vec![Box::new(steam.clone())],
    );
    world
        .at(
            Duration::ZERO,
            Event::Start(process(1, "C:/Steam/steamapps/common/Lumen/Lumen.exe")),
        )
        .at(
            Duration::ZERO,
            Event::Start(process(
                2,
                "C:/Steam/steamapps/common/Lumen/Engine/Binaries/Win64/LumenHelper.exe",
            )),
        )
        .at(
            Duration::ZERO,
            Event::Start(process(
                3,
                "C:/Steam/steamapps/common/Lumen/Engine/Binaries/Win64/crashpad_handler.exe",
            )),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 120, |_| {});
    assert_eq!(program_names(&agent), ["Lumen", "LumenHelper"]);
    assert_eq!(rows(&agent).len(), 1, "{:?}", rows(&agent));
    let live = agent.live();
    assert_eq!(name(&live), Some("Prototype Lumen"));
    assert!(
        (110_000..=125_000).contains(&live.today_active_ms),
        "{live:?}"
    );

    // L'exécutable lancé en premier se ferme, l'autre tourne encore : la
    // session continue.
    world.apply(Event::Stop(1));
    play(&mut agent, &mut world, 30, |_| {});
    assert_eq!(rows(&agent).len(), 1, "{:?}", rows(&agent));
    assert!(rows(&agent)[0].2);

    world.apply(Event::Stop(2));
    world.apply(Event::Stop(3));
    play(&mut agent, &mut world, 10, |_| {});
    let closed = rows(&agent);
    assert_eq!(closed.len(), 1, "{closed:?}");
    assert!(!closed[0].2);

    // Relancé par l'autre exécutable seul : une nouvelle session.
    world.apply(Event::Start(process(
        4,
        "C:/Steam/steamapps/common/Lumen/Engine/Binaries/Win64/LumenHelper.exe",
    )));
    play(&mut agent, &mut world, 10, |_| {});
    assert_eq!(rows(&agent).len(), 2);
    let carrier: String = agent
        .store
        .connection()
        .query_row(
            "SELECT p.display_name FROM session s JOIN program p ON p.id = s.program_id
             ORDER BY s.id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(carrier, "LumenHelper");
}

/// Le nom officiel arrive par les jaquettes, hors du sondage : l'état en
/// direct le prend sans attendre le point de contrôle suivant.
#[test]
fn an_official_name_shows_without_waiting_for_a_checkpoint() {
    let (_dir, mut world, mut agent) = setup();
    start_games(&mut world);
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 10, |_| {});
    let game = agent.live().current.unwrap().game_id;
    agent
        .store
        .set_metadata(
            game,
            &tdj_store::MetadataOutcome {
                official_name: Some("Hades (officiel)".into()),
                cover: None,
            },
            0,
        )
        .unwrap();
    assert_eq!(name(&agent.live()), Some("Hades"));
    agent.reread_names();
    assert_eq!(name(&agent.live()), Some("Hades (officiel)"));
}

/// Sous Windows, un processus ne dit pas de quel jeu Steam il vient : le
/// relevé des amis part du jeu reconnu
/// (specs/002-amis-de-jeu).
#[test]
fn friends_are_read_for_a_steam_game_known_only_by_its_path() {
    use tdj_core::friends::{Friend, Reading, Tie};
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(START);
    let steam = FakeSteam::default();
    steam
        .0
        .lock()
        .unwrap()
        .push(tdj_core::launcher::InstalledGame {
            launcher: tdj_core::model::Launcher::Steam,
            external_id: "4000".into(),
            name: "Prototype Lumen".into(),
            install_dirs: vec!["C:/Steam/steamapps/common/Lumen".into()],
            executables: Vec::new(),
        });
    let mut agent = agent_full(&dir, &world, world.autostart(), vec![Box::new(steam)]);
    let mut friends = Friends::new(Arc::new(|| {
        Some(Reading {
            app: 4000,
            placed: true,
            friends: vec![Friend {
                external_id: "9".into(),
                name: "Ada".into(),
                tie: Tie::Together,
            }],
        })
    }));
    let start = Instant::now();
    let mut poll = |agent: &mut TestAgent, seconds: u64| {
        let now = start + Duration::from_secs(seconds);
        agent.poll_friends(&mut friends, now);
        while !friends.is_settled() {
            std::thread::yield_now();
            agent.poll_friends(&mut friends, now);
        }
    };
    let together = |agent: &TestAgent| -> Option<i64> {
        agent
            .store
            .connection()
            .query_row("SELECT SUM(together_ms) FROM session_friend", [], |r| {
                r.get(0)
            })
            .unwrap()
    };
    world
        .at(
            Duration::ZERO,
            Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(1)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 60, |_| {});
    poll(&mut agent, 0);
    play(&mut agent, &mut world, 60, |_| {});
    poll(&mut agent, 60);
    assert_eq!(together(&agent), None, "Hades ne vient pas de Steam");

    world
        .at(Duration::ZERO, Event::Stop(1))
        .at(
            Duration::ZERO,
            Event::Start(process(2, "C:/Steam/steamapps/common/Lumen/Lumen.exe")),
        )
        .at(Duration::ZERO, Event::Foreground(Foreground::Process(2)));
    world.advance(Duration::ZERO);
    play(&mut agent, &mut world, 60, |_| {});
    poll(&mut agent, 120);
    play(&mut agent, &mut world, 60, |_| {});
    poll(&mut agent, 180);
    assert_eq!(together(&agent), Some(60_000));

    // Dix minutes sans rien toucher, le jeu devant : le suivi les compte
    // d'abord, puis les retire. Ada ne les a jamais eues.
    for minute in 4..14 {
        let mut waited = Duration::ZERO;
        while waited < Duration::from_secs(60) {
            let next = agent.tick().next;
            world.advance(next);
            waited += next;
        }
        poll(&mut agent, minute * 60);
    }
    assert_eq!(together(&agent), Some(60_000));
}
