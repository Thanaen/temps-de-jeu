//! T038 : l'agent de bout en bout, sur les sources factices de
//! `tdj_core::testing` et une vraie base temporaire. Le temps est simulé :
//! chaque sondage fait avancer le monde de l'intervalle que l'agent demande.
//!
//! Il n'y a aucun accès réseau (FR-037) : l'agent n'a pas de code réseau, et
//! rien ici n'en ouvre. Ses seules entrées sont les sources du système, les
//! fichiers voisins d'un exécutable et la base.

use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::tz::TimeZone;
use tdj_agent::Agent;
use tdj_core::clock::Timestamp;
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;
use tdj_core::platform::{Foreground, ProcessInfo};
use tdj_core::protocol::Live;
use tdj_core::testing::{Event, World, process};
use tdj_launchers::{CatalogError, LauncherCatalog};
use tdj_store::{ReadStore, Store};

/// 2025-12-06 06:26:40 UTC.
const START: Timestamp = Timestamp(1_765_000_000_000);

const CELESTE_APP_ID: u32 = 504_230;

/// Steam avec un seul jeu installé.
struct FakeSteam {
    dir: PathBuf,
}

impl LauncherCatalog for FakeSteam {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        Ok(vec![InstalledGame {
            launcher: Launcher::Steam,
            external_id: CELESTE_APP_ID.to_string(),
            name: "Celeste".into(),
            install_dirs: vec![self.dir.clone()],
            executables: Vec::new(),
        }])
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn path_text(path: &Path) -> &str {
    path.to_str().unwrap()
}

struct Machine {
    data: tempfile::TempDir,
    games: tempfile::TempDir,
    world: World,
}

impl Machine {
    fn database(&self) -> PathBuf {
        self.data.path().join(tdj_store::DATABASE_FILE)
    }

    fn agent(
        &self,
    ) -> Agent<
        tdj_core::testing::FakeClock,
        tdj_core::testing::FakeProcesses,
        tdj_core::testing::FakeForeground,
        tdj_core::testing::FakeActivity,
        tdj_core::testing::FakePower,
        tdj_core::testing::FakeAutostart,
    > {
        let world = &self.world;
        let probe = world.probe();
        let steam = FakeSteam {
            dir: self.games.path().join("steamapps/common/Celeste"),
        };
        let store = Store::open(&self.database()).unwrap();
        Agent::start(
            probe,
            world.autostart(),
            store,
            vec![Box::new(steam)],
            TimeZone::UTC,
        )
        .unwrap()
    }
}

type Rows = Vec<Row>;

#[derive(Debug)]
struct Row {
    program: String,
    detection: String,
    origin_game: Option<i64>,
    started_at: i64,
    ended_at: i64,
    active_ms: i64,
    launched_ms: i64,
    is_open: bool,
}

fn sessions(db: &Path) -> Rows {
    let read = ReadStore::open(db).unwrap();
    let mut statement = read
        .connection()
        .prepare(
            "SELECT p.display_name, s.detection, s.origin_game_id, s.started_at, s.ended_at,
                    s.active_ms, s.launched_ms, s.is_open
             FROM session s JOIN program p ON p.id = s.program_id
             ORDER BY s.started_at, s.id",
        )
        .unwrap();
    statement
        .query_map([], |r| {
            Ok(Row {
                program: r.get(0)?,
                detection: r.get(1)?,
                origin_game: r.get(2)?,
                started_at: r.get(3)?,
                ended_at: r.get(4)?,
                active_ms: r.get(5)?,
                launched_ms: r.get(6)?,
                is_open: r.get(7)?,
            })
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn count(db: &Path, sql: &str) -> i64 {
    ReadStore::open(db)
        .unwrap()
        .connection()
        .query_row(sql, [], |r| r.get(0))
        .unwrap()
}

/// Joue jusqu'à `until` secondes de temps simulé, une action de
/// l'utilisateur à chaque sondage. `each` voit l'état après chacun.
fn play<C, P, F, A, W, S>(
    agent: &mut Agent<C, P, F, A, W, S>,
    world: &mut World,
    until: u64,
    mut each: impl FnMut(&Live),
) where
    C: tdj_core::clock::Clock,
    P: tdj_core::platform::ProcessSource,
    F: tdj_core::platform::ForegroundSource,
    A: tdj_core::platform::ActivitySource,
    W: tdj_core::platform::PowerEvents,
    S: tdj_core::platform::Autostart,
{
    let mut elapsed = Duration::ZERO;
    while elapsed < secs(until) {
        world.apply(Event::Input);
        let tick = agent.tick();
        each(&agent.live());
        world.advance(tick.next);
        elapsed += tick.next;
    }
}

fn near(actual_ms: i64, expected_s: i64) {
    let expected = expected_s * 1000;
    assert!(
        (actual_ms - expected).abs() <= 15_000,
        "{actual_ms} ms au lieu de {expected} ms"
    );
}

fn steam_celeste(path: &Path) -> ProcessInfo {
    let mut celeste = process(1, path_text(&path.join("Celeste.exe")));
    celeste.steam_app_id = Some(CELESTE_APP_ID);
    celeste
}

fn machine() -> Machine {
    Machine {
        data: tempfile::tempdir().unwrap(),
        games: tempfile::tempdir().unwrap(),
        world: World::new(START),
    }
}

#[test]
fn three_games_an_unrecognized_program_and_a_fullscreen_browser() {
    let mut machine = machine();
    let celeste_dir = machine.games.path().join("steamapps/common/Celeste");
    let unity_dir = machine.games.path().join("inconnu");
    std::fs::create_dir_all(&unity_dir).unwrap();
    std::fs::write(unity_dir.join("UnityPlayer.dll"), b"").unwrap();

    machine
        // Celeste (Steam) de 0 à 600 s, au premier plan d'abord.
        .world
        .at(secs(0), Event::Start(steam_celeste(&celeste_dir)))
        .at(secs(0), Event::Foreground(Foreground::Process(1)))
        // Un navigateur ouvert depuis le début.
        .at(
            secs(0),
            Event::Start(process(5, "C:/Program Files/Google/Chrome/chrome.exe")),
        )
        // Un programme Unity que personne ne connaît.
        .at(
            secs(100),
            Event::Start(process(4, path_text(&unity_dir.join("jeu.exe")))),
        )
        // Hades (catalogue embarqué), au premier plan de 300 à 700 s.
        .at(
            secs(120),
            Event::Start(process(2, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(secs(300), Event::Foreground(Foreground::Process(2)))
        // RetroArch (émulateur).
        .at(secs(400), Event::Start(process(3, "C:/Emu/RetroArch.exe")))
        .at(secs(600), Event::Stop(1))
        .at(secs(700), Event::Stop(2))
        .at(secs(700), Event::Foreground(Foreground::Process(3)))
        .at(secs(800), Event::Foreground(Foreground::Process(4)))
        .at(secs(900), Event::Stop(4))
        .at(secs(900), Event::Foreground(Foreground::Process(3)))
        .at(secs(1000), Event::Stop(3))
        // Le navigateur en plein écran, au premier plan, plus de deux minutes.
        .at(secs(1000), Event::Foreground(Foreground::Process(5)))
        .at(secs(1000), Event::Fullscreen(5, Some(true)))
        .at(secs(1400), Event::Stop(5));

    let mut agent = machine.agent();
    let mut world = machine.world.clone();
    let mut seen_chrome = false;
    play(&mut agent, &mut world, 1450, |live| {
        // Jamais le navigateur parmi les jeux en cours.
        seen_chrome |= live
            .current
            .as_ref()
            .is_some_and(|c| c.name.to_lowercase().contains("chrome"));
    });
    assert!(!seen_chrome);

    let db = machine.database();
    let rows = sessions(&db);
    let programs: Vec<_> = rows.iter().map(|r| r.program.as_str()).collect();
    assert_eq!(
        programs,
        ["Celeste", "jeu", "Hades", "RetroArch"],
        "{rows:#?}"
    );
    assert!(rows.iter().all(|r| !r.is_open));

    let by_name = |name: &str| rows.iter().find(|r| r.program == name).unwrap();
    let celeste = by_name("Celeste");
    assert_eq!(celeste.detection, "launcher:steam");
    near(celeste.launched_ms, 600);
    // Au premier plan jusqu'à ce que Hades le prenne, à 300 s.
    near(celeste.active_ms, 300);

    let hades = by_name("Hades");
    assert_eq!(hades.detection, "catalog");
    near(hades.launched_ms, 580);
    near(hades.active_ms, 400);

    let retroarch = by_name("RetroArch");
    assert_eq!(retroarch.detection, "emulator");
    near(retroarch.launched_ms, 600);
    near(retroarch.active_ms, 200);

    // Non reconnu : suivi à part, sans jeu d'origine, donc hors des stats.
    let unity = by_name("jeu");
    assert_eq!(unity.detection, "heuristic");
    assert_eq!(unity.origin_game, None);
    near(unity.launched_ms, 800);
    near(unity.active_ms, 100);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM game"), 3);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM program WHERE state = 'unrecognized'"
        ),
        1
    );
    let origins: Vec<_> = rows.iter().filter_map(|r| r.origin_game).collect();
    assert_eq!(origins.len(), 3);

    // Le navigateur n'a laissé aucune trace : ni programme, ni session.
    assert_eq!(count(&db, "SELECT COUNT(*) FROM program"), 4);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM program WHERE lower(identity) LIKE '%chrome%'"
        ),
        0
    );

    // Les stats du jour ne comptent que les trois jeux.
    let today = "2025-12-06";
    let store = Store::open(&db).unwrap();
    let stats = store.today_active_ms(today).unwrap();
    assert_eq!(
        stats,
        celeste.active_ms + hades.active_ms + retroarch.active_ms
    );
    assert_eq!(agent.live().unrecognized_pending, 1);
}

#[test]
fn a_crash_loses_less_than_a_minute_and_the_next_agent_starts_clean() {
    let mut machine = machine();
    machine
        .world
        .at(secs(0), Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(1)));
    let mut world = machine.world.clone();
    let db = machine.database();

    let mut agent = machine.agent();
    play(&mut agent, &mut world, 170, |_| {});
    let open = sessions(&db);
    assert_eq!(open.len(), 1);
    assert!(open[0].is_open);
    let at_crash = &open[0];
    // Les points de contrôle tiennent la session à moins d'une minute du vrai.
    assert!(
        at_crash.launched_ms >= 170_000 - 60_000 - 10_000,
        "{at_crash:?}"
    );
    let (checkpoint_end, checkpoint_active) = (at_crash.ended_at, at_crash.active_ms);

    // L'agent meurt sans rien clore ; le jeu, lui, continue.
    drop(agent);
    world.advance(secs(30));
    let mut agent = machine.agent();
    let closed = sessions(&db);
    assert_eq!(closed.len(), 1);
    assert!(!closed[0].is_open);
    assert_eq!(closed[0].ended_at, checkpoint_end);
    assert_eq!(closed[0].active_ms, checkpoint_active);

    // Le jeu tourne encore : une nouvelle session s'ouvre, pour le même jeu.
    play(&mut agent, &mut world, 40, |_| {});
    let rows = sessions(&db);
    assert_eq!(rows.len(), 2);
    assert!(rows[1].is_open);
    assert!(rows[1].started_at > rows[0].ended_at);
    assert_eq!(rows[0].origin_game, rows[1].origin_game);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM game"), 1);

    // Quitter proprement clôt sur la vraie mesure.
    agent.stop();
    let rows = sessions(&db);
    assert!(rows.iter().all(|r| !r.is_open));
}

/// Le jeu se ferme et se relance une minute plus tard (mise à jour,
/// plantage) : une seule session à sa clôture (#110). Relancé 3 minutes
/// après, il en ouvre une nouvelle.
#[test]
fn only_a_relaunch_within_two_minutes_continues_the_session() {
    let mut machine = machine();
    machine
        .world
        .at(secs(0), Event::Start(process(1, "C:/Jeux/Hades/Hades.exe")))
        .at(secs(0), Event::Foreground(Foreground::Process(1)))
        .at(secs(300), Event::Stop(1))
        .at(
            secs(360),
            Event::Start(process(2, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(secs(360), Event::Foreground(Foreground::Process(2)))
        .at(secs(600), Event::Stop(2))
        .at(
            secs(780),
            Event::Start(process(3, "C:/Jeux/Hades/Hades.exe")),
        )
        .at(secs(780), Event::Foreground(Foreground::Process(3)))
        .at(secs(900), Event::Stop(3));
    let mut world = machine.world.clone();
    let db = machine.database();

    let mut agent = machine.agent();
    play(&mut agent, &mut world, 960, |_| {});
    let rows = sessions(&db);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|r| !r.is_open));
    // La première couvre la coupure, sans la compter.
    near(rows[0].ended_at - rows[0].started_at, 600);
    near(rows[0].launched_ms, 540);
    near(rows[0].active_ms, 540);
    near(rows[1].launched_ms, 120);
}
