//! Une heure simulée de l'agent, fenêtre fermée (SC-006), partagée par le
//! banc `benches/agent_idle.rs` et les garde-fous de `tests/sobriety.rs`.
//!
//! L'agent tourne sur les sources factices de `tdj_core::testing` et une
//! vraie base dans un dossier jetable. Le temps est simulé : chaque sondage
//! fait avancer le monde de l'intervalle que l'agent demande, si bien qu'une
//! heure se joue en une fraction de seconde. Ce qui se compte (sondages,
//! écritures, trames du journal) est exact ; le processeur est celui que
//! l'agent dépense pour ses sondages, hors lecture réelle du système
//! (`scripts/bench-agent.sh` la mesure sous Linux).

// Les garde-fous ne lisent que les comptages ; le banc lit tout.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use tdj_agent::Agent;
use tdj_core::clock::Timestamp;
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;
use tdj_core::platform::Foreground;
use tdj_core::testing::{Event, World, process};
use tdj_launchers::{CatalogError, LauncherCatalog};
use tdj_store::Store;

/// 2025-12-06 06:26:40 UTC.
const START: Timestamp = Timestamp(1_765_000_000_000);
const APP_ID: u32 = 900_000;
const GAME_PID: u32 = 1;
const HOUR: Duration = Duration::from_secs(3600);
/// Avant la mesure : démarrage (migrations, réglages, import des launchers)
/// et ouverture de la session, qui ne se répètent pas d'heure en heure.
const WARMUP: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Un jeu Steam au premier plan toute l'heure, l'utilisateur actif.
    Game,
    /// Aucun jeu.
    Idle,
}

impl Scenario {
    pub fn name(self) -> &'static str {
        match self {
            Scenario::Game => "jeu",
            Scenario::Idle => "repos",
        }
    }
}

/// Ce que l'agent a fait pendant l'heure mesurée.
#[derive(Debug, Clone, Copy)]
pub struct Hour {
    /// Sondages, donc réveils de la boucle de suivi.
    pub polls: u32,
    /// Sondages qui ont changé au moins une ligne de la base.
    pub writing_polls: u32,
    /// Trames ajoutées au journal de la base (une page de 4 Kio chacune).
    pub wal_frames: i64,
    /// Temps passé sur un cœur par le fil qui sonde.
    pub cpu: Duration,
    /// Mémoire résidente du processus du banc gagnée pendant l'heure, en
    /// kibioctets (Linux seulement).
    pub rss_growth_kib: Option<i64>,
}

/// Steam avec le jeu du banc installé.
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
            external_id: APP_ID.to_string(),
            name: "Banc".into(),
            install_dirs: vec![self.dir.clone()],
            executables: Vec::new(),
        }])
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

/// Joue une heure de `scenario` avec `background` processus qui ne sont pas
/// des jeux, pour approcher un bureau réel.
pub fn simulate(scenario: Scenario, background: u32) -> Hour {
    let data = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let game_dir = games.path().join("steamapps/common/Banc");
    let database = data.path().join(tdj_store::DATABASE_FILE);

    let mut world = World::new(START);
    for pid in 0..background {
        let path = format!("/usr/lib/banc/service-{pid}");
        world.apply(Event::Start(process(1000 + pid, &path)));
    }
    if scenario == Scenario::Game {
        let mut game = process(GAME_PID, &text(&game_dir.join("banc")));
        game.steam_app_id = Some(APP_ID);
        world.apply(Event::Start(game));
        world.apply(Event::Foreground(Foreground::Process(GAME_PID)));
    }

    let steam = FakeSteam { dir: game_dir };
    let store = Store::open(&database).unwrap();
    let mut agent = Agent::start(
        world.probe(),
        world.autostart(),
        store,
        vec![Box::new(steam)],
        TimeZone::UTC,
    )
    .unwrap();

    let mut poll = |world: &mut World| {
        if scenario == Scenario::Game {
            world.apply(Event::Input);
        }
        let tick = agent.tick();
        world.advance(tick.next);
        (tick.next, tick.wrote)
    };

    let mut elapsed = Duration::ZERO;
    while elapsed < WARMUP {
        elapsed += poll(&mut world).0;
    }
    assert_eq!(wal_checkpoint(&database, "TRUNCATE"), (0, 0, 0));

    let rss = rss_kib();
    let cpu = ThreadCpu::now();
    let (mut polls, mut writing_polls) = (0, 0);
    let mut elapsed = Duration::ZERO;
    while elapsed < HOUR {
        let (next, wrote) = poll(&mut world);
        elapsed += next;
        polls += 1;
        writing_polls += u32::from(wrote);
    }
    let cpu = cpu.elapsed();
    let rss_growth_kib = rss.zip(rss_kib()).map(|(before, after)| after - before);

    if scenario == Scenario::Game {
        assert!(
            agent.live().current.is_some(),
            "le jeu du banc n'a pas été reconnu"
        );
    }
    let wal_frames = wal_checkpoint(&database, "PASSIVE").1;
    Hour {
        polls,
        writing_polls,
        wal_frames,
        cpu,
        rss_growth_kib,
    }
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// (bloqué, trames dans le journal, trames recopiées dans la base).
fn wal_checkpoint(database: &Path, mode: &str) -> (i64, i64, i64) {
    rusqlite::Connection::open(database)
        .unwrap()
        .query_row(&format!("PRAGMA wal_checkpoint({mode})"), [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap()
}

/// Temps de processeur du fil courant : `schedstat` sous Linux, à la
/// nanoseconde ; ailleurs le temps écoulé, qui le majore (le sondage ne
/// rend la main qu'aux `fsync` des commits).
enum ThreadCpu {
    Schedstat(u64),
    Wall(Instant),
}

impl ThreadCpu {
    fn now() -> ThreadCpu {
        match schedstat_ns() {
            Some(ns) => ThreadCpu::Schedstat(ns),
            None => ThreadCpu::Wall(Instant::now()),
        }
    }

    fn elapsed(&self) -> Duration {
        match self {
            ThreadCpu::Schedstat(before) => {
                Duration::from_nanos(schedstat_ns().unwrap().saturating_sub(*before))
            }
            ThreadCpu::Wall(start) => start.elapsed(),
        }
    }
}

fn schedstat_ns() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    text.split_whitespace().next()?.parse().ok()
}

fn rss_kib() -> Option<i64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}
