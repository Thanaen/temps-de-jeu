//! Une heure simulée de l'agent, fenêtre fermée (SC-006), partagée par le
//! banc `benches/agent_idle.rs` et les garde-fous de `tests/sobriety.rs`.
//!
//! L'agent tourne sur les sources factices de `tdj_core::testing` et une
//! vraie base dans un dossier jetable. Le temps est simulé : chaque sondage
//! fait avancer le monde de l'intervalle que l'agent demande, si bien qu'une
//! heure se joue en une fraction de seconde. Ce qui se compte (sondages,
//! écritures, trames du journal, relectures des catalogues) est exact. Le
//! processeur mesuré est celui du fil qui sonde, sources factices comprises
//! mais sans lecture réelle du système ni les autres fils de l'agent :
//! `scripts/bench-agent.sh` mesure le vrai agent (docs/perf/sobriete.md).

// Les garde-fous ne lisent que les comptages ; le banc lit tout.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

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
pub struct Report {
    /// Sondages de la boucle de suivi : ses réveils.
    pub polls: u32,
    /// Sondages qui ont changé au moins une ligne de la base.
    pub writing_polls: u32,
    /// Trames ajoutées au journal de la base (une page chacune).
    pub wal_frames: i64,
    /// Relectures des catalogues des launchers, le travail périodique le plus
    /// cher (docs/perf/classement.md).
    pub catalog_reads: u32,
    /// Temps passé sur un cœur par le fil qui sonde (Linux seulement).
    pub cpu: Option<Duration>,
    /// Mémoire résidente du processus gagnée pendant l'heure, en kibioctets
    /// (Linux seulement).
    pub rss_growth_kib: Option<i64>,
}

/// Steam avec le jeu du banc installé ; compte ses relectures.
struct FakeSteam {
    dir: PathBuf,
    reads: Arc<AtomicU32>,
}

impl LauncherCatalog for FakeSteam {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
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
pub fn play(scenario: Scenario, background: u32) -> Report {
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
        let mut game = process(GAME_PID, game_dir.join("banc").to_str().unwrap());
        game.steam_app_id = Some(APP_ID);
        world.apply(Event::Start(game));
        world.apply(Event::Foreground(Foreground::Process(GAME_PID)));
    }

    let reads = Arc::new(AtomicU32::new(0));
    let steam = FakeSteam {
        dir: game_dir,
        reads: Arc::clone(&reads),
    };
    let store = Store::open(&database).unwrap();
    let mut agent = Agent::start(
        world.probe(),
        world.autostart(),
        store,
        vec![Box::new(steam)],
        TimeZone::UTC,
    )
    .unwrap();

    // Un sondage qui ne rendrait plus la main (intervalle nul) ferait
    // tourner le test sans fin : c'est une régression à signaler.
    let mut polls = 0;
    let mut poll = |world: &mut World| {
        polls += 1;
        assert!(polls < 10_000, "l'agent sonde sans s'arrêter");
        if scenario == Scenario::Game {
            world.apply(Event::Input);
        }
        let tick = agent.tick();
        world.advance(tick.next);
        tick
    };

    let mut elapsed = Duration::ZERO;
    while elapsed < WARMUP {
        elapsed += poll(&mut world).next;
    }
    truncate_wal(&database);
    reads.store(0, Ordering::Relaxed);

    let rss = rss_kib();
    let cpu = thread_cpu();
    let (mut measured, mut writing_polls) = (0, 0);
    let mut elapsed = Duration::ZERO;
    while elapsed < HOUR {
        let tick = poll(&mut world);
        elapsed += tick.next;
        measured += 1;
        writing_polls += u32::from(tick.wrote);
    }
    let cpu = cpu.zip(thread_cpu()).map(|(before, after)| after - before);
    let rss_growth_kib = rss.zip(rss_kib()).map(|(before, after)| after - before);

    if scenario == Scenario::Game {
        assert!(
            agent.live().current.is_some(),
            "le jeu du banc n'a pas été reconnu"
        );
    }
    Report {
        polls: measured,
        writing_polls,
        wal_frames: wal_frames(&database),
        catalog_reads: reads.load(Ordering::Relaxed),
        cpu,
        rss_growth_kib,
    }
}

/// Vide le journal : la mesure ne compte que ce que l'heure y ajoute.
fn truncate_wal(database: &Path) {
    let (busy, frames, _): (i64, i64, i64) = rusqlite::Connection::open(database)
        .unwrap()
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!((busy, frames), (0, 0), "journal non vidé");
}

/// Trames dans le journal, sans le recopier dans la base.
fn wal_frames(database: &Path) -> i64 {
    rusqlite::Connection::open(database)
        .unwrap()
        .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| r.get(1))
        .unwrap()
}

/// Temps de processeur du fil courant, à la nanoseconde.
fn thread_cpu() -> Option<Duration> {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    let ns = text.split_whitespace().next()?.parse().ok()?;
    Some(Duration::from_nanos(ns))
}

fn rss_kib() -> Option<i64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}
