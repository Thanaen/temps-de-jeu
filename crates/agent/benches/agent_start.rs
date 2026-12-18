//! Banc du démarrage de l'agent (docs/perf/demarrage-agent.md) : ce que
//! l'agent fait à l'ouverture de session, sur une base existante, jusqu'à
//! la fin de son premier sondage.
//!
//! `cargo bench -p tdj-agent --bench agent_start -- <base> [exécutions] [processus]`
//!
//! `<base>` est une base enregistrée (`bench-stats` de tdj-store la
//! fabrique, docs/perf/agregats.md), recopiée dans un dossier jetable à
//! chaque exécution. Chaque étape de `Agent::start` est aussi chronométrée
//! seule, sur sa propre copie, ainsi que la fusion qui suit la clôture d'une
//! session. Le premier sondage voit `processus`
//! programmes qui ne sont pas des jeux. Rend la médiane, le minimum et le
//! maximum en millisecondes.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::tz::TimeZone;
use tdj_agent::Agent;
use tdj_core::clock::Timestamp;
use tdj_core::model::SessionId;
use tdj_core::testing::{
    Event, FakeActivity, FakeAutostart, FakeClock, FakeForeground, FakePower, FakeProcesses, World,
    process,
};
use tdj_store::Store;

/// Une étape chronométrée : la base, le nombre de processus, la durée.
type Step = fn(&Path, u32) -> Duration;

type BenchAgent =
    Agent<FakeClock, FakeProcesses, FakeForeground, FakeActivity, FakePower, FakeAutostart>;

/// 2026-12-10 12:00 UTC : le dernier jour de l'historique de `bench-stats`.
const NOW: Timestamp = Timestamp(1_796_904_000_000);

fn main() {
    // `cargo bench` passe `--bench` au programme.
    let mut args = std::env::args().skip(1).filter(|a| !a.starts_with("--"));
    // `cargo bench -p tdj-agent` lance aussi ce banc, sans base : il le dit
    // et laisse les autres bancs tourner.
    let Some(source) = args.next().map(PathBuf::from) else {
        println!("agent_start : donner le chemin d'une base, voir docs/perf/demarrage-agent.md");
        return;
    };
    let mut numbers = args.filter_map(|a| a.parse::<u32>().ok());
    let runs = numbers.next().unwrap_or(9).max(1);
    let background = numbers.next().unwrap_or(300);

    // La base telle qu'un premier démarrage la laisse : les démarrages
    // suivants, le cas courant, n'ont plus rien à fusionner ni à clore.
    let prepared = tempfile::tempdir().unwrap();
    let base = prepared.path().join(tdj_store::DATABASE_FILE);
    std::fs::copy(&source, &base).unwrap();
    drop(start(&base, 0));

    let sessions: i64 = rusqlite::Connection::open(&base)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM session", [], |r| r.get(0))
        .unwrap();
    println!(
        "base {} : {sessions} sessions ; {runs} exécutions, {background} processus",
        source.display()
    );

    let steps: [(&str, Step); 7] = [
        ("ouverture et migrations", |db, _| {
            let begin = Instant::now();
            drop(Store::open(db).unwrap());
            begin.elapsed()
        }),
        ("clôture et purge", |db, _| {
            on_open_store(db, |store| drop(store.on_agent_start(NOW.0).unwrap()))
        }),
        ("oubli des exclus", |db, _| {
            on_open_store(db, |store| {
                store.forget_excluded(|_| false).unwrap();
            })
        }),
        ("fusion des sessions", |db, _| {
            on_open_store(db, |store| store.coalesce_sessions().unwrap())
        }),
        ("fusion d'un jeu à sa clôture", |db, _| {
            // Le jeu 1 est l'un des dix jeux favoris de `bench-stats`.
            let last: i64 = rusqlite::Connection::open(db)
                .unwrap()
                .query_row(
                    "SELECT id FROM session WHERE origin_game_id = 1
                     ORDER BY started_at DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            on_open_store(db, |store| {
                store.coalesce_sessions_after(SessionId(last)).unwrap()
            })
        }),
        ("Agent::start", |db, n| {
            let begin = Instant::now();
            drop(start(db, n));
            begin.elapsed()
        }),
        ("Agent::start + 1er sondage", |db, n| {
            let begin = Instant::now();
            let (_world, mut agent) = start(db, n);
            agent.tick();
            begin.elapsed()
        }),
    ];

    println!(
        "{:<30} {:>9} {:>9} {:>9}",
        "étape (ms)", "médiane", "min", "max"
    );
    for (name, step) in steps {
        let mut times: Vec<Duration> = (0..runs)
            .map(|_| {
                let dir = tempfile::tempdir().unwrap();
                let db = dir.path().join(tdj_store::DATABASE_FILE);
                std::fs::copy(&base, &db).unwrap();
                step(&db, background)
            })
            .collect();
        times.sort();
        let n = times.len();
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let median = (times[(n - 1) / 2] + times[n / 2]) / 2;
        println!(
            "{:<30} {:>9.2} {:>9.2} {:>9.2}",
            name,
            ms(median),
            ms(times[0]),
            ms(times[n - 1])
        );
    }
}

/// Le temps de `step` sur la base `db` déjà ouverte.
fn on_open_store(db: &Path, step: impl FnOnce(&mut Store)) -> Duration {
    let mut store = Store::open(db).unwrap();
    let begin = Instant::now();
    step(&mut store);
    begin.elapsed()
}

/// L'agent démarré sur `db`, devant `background` processus.
fn start(db: &Path, background: u32) -> (World, BenchAgent) {
    let mut world = World::new(NOW);
    for pid in 0..background {
        let path = format!("/usr/lib/banc/service-{pid}");
        world.apply(Event::Start(process(1000 + pid, &path)));
    }
    let agent = Agent::start(
        world.probe(),
        world.autostart(),
        Store::open(db).unwrap(),
        Vec::new(),
        TimeZone::UTC,
    )
    .unwrap();
    (world, agent)
}
