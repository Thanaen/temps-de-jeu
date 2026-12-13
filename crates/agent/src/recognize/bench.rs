//! Banc du classement des programmes (docs/perf/classement.md) : ce que
//! coûte `Recognizer::key_for` pour les processus d'un bureau, au premier
//! sondage, aux sondages suivants et après une relecture des catalogues.
//!
//! `cargo test --release -p tdj-agent --lib recognize::bench -- --ignored
//! --nocapture`. Variables : `TDJ_BENCH_PROCS` (processus, 400),
//! `TDJ_BENCH_IDENTITIES` (programmes distincts, 120), `TDJ_BENCH_GAMES`
//! (jeux installés, 300), `TDJ_BENCH_SIBLINGS` (fichiers voisins d'un
//! programme du système, 2 000), `TDJ_BENCH_RUNS` (exécutions, 11).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::Launcher;
use tdj_core::testing::process;
use tdj_launchers::CatalogError;

use super::*;

const NOW: Timestamp = Timestamp(1_765_000_000_000);

struct Catalog(Arc<Mutex<Vec<InstalledGame>>>);

impl LauncherCatalog for Catalog {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

fn var(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Médiane, minimum et maximum, en microsecondes.
fn spread(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    format!(
        "{:>9.0} {:>9.0} {:>9.0}",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    )
}

#[test]
#[ignore = "banc, à lancer en release"]
fn bench_recognizer() {
    let procs = var("TDJ_BENCH_PROCS", 400);
    let identities = var("TDJ_BENCH_IDENTITIES", 120).max(2);
    let games = var("TDJ_BENCH_GAMES", 300);
    let siblings = var("TDJ_BENCH_SIBLINGS", 2_000);
    let runs = var("TDJ_BENCH_RUNS", 11).max(1);

    let root = tempfile::tempdir().unwrap();
    // Un dossier du système plein de fichiers (comme /usr/bin), où vivent
    // les programmes sans indice ; quelques jeux installés à part.
    let system = root.path().join("bin");
    std::fs::create_dir_all(&system).unwrap();
    for n in 0..siblings {
        std::fs::write(system.join(format!("outil-{n}")), b"").unwrap();
    }
    let installed: Vec<InstalledGame> = (0..games)
        .map(|n| InstalledGame {
            launcher: Launcher::Steam,
            external_id: (10_000 + n).to_string(),
            name: format!("Jeu {n}"),
            install_dirs: vec![root.path().join(format!("steam/common/Jeu {n}"))],
            executables: Vec::new(),
        })
        .collect();
    let played = identities / 10;
    let exes: Vec<String> = (0..identities)
        .map(|n| {
            if n < played {
                let dir = root.path().join(format!("steam/common/Jeu {n}"));
                std::fs::create_dir_all(&dir).unwrap();
                dir.join(format!("jeu{n}")).display().to_string()
            } else {
                system.join(format!("outil-{n}")).display().to_string()
            }
        })
        .collect();
    let snapshot: Vec<ProcessInfo> = (0..procs)
        .map(|pid| process(pid as u32 + 100, &exes[pid % identities]))
        .collect();

    let mut cold = Vec::new();
    let mut warm = Vec::new();
    let mut reloaded = Vec::new();
    for run in 0..runs {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("t.db")).unwrap();
        let catalog = Catalog(Arc::new(Mutex::new(installed.clone())));
        let mut recognizer = Recognizer::new(vec![Box::new(catalog)], Monotonic(Duration::ZERO));
        let mut poll = |recognizer: &mut Recognizer, mono: Duration| {
            let start = Instant::now();
            let keys = snapshot
                .iter()
                .filter_map(|info| {
                    recognizer.key_for(&mut store, info, Duration::ZERO, NOW, Monotonic(mono))
                })
                .count();
            (start.elapsed().as_secs_f64() * 1e6, keys)
        };
        let (time, keys) = poll(&mut recognizer, Duration::ZERO);
        cold.push(time);
        warm.push(poll(&mut recognizer, Duration::from_secs(5)).0);
        // Quinze minutes plus tard : catalogues relus, programmes sans indice
        // réexaminés.
        let later = CATALOG_REFRESH + Duration::from_secs(5);
        let start = Instant::now();
        recognizer.refresh_if_due(Monotonic(later));
        let refresh = start.elapsed().as_secs_f64() * 1e6;
        reloaded.push(refresh + poll(&mut recognizer, later).0);
        if run == 0 {
            println!(
                "{procs} processus, {identities} programmes, {games} jeux installés, \
                 {siblings} voisins ; {keys} processus suivis ; {runs} exécutions"
            );
            println!(
                "{:<26} {:>9} {:>9} {:>9}",
                "sondage", "méd. µs", "min µs", "max µs"
            );
        }
    }
    println!("{:<26} {}", "premier", spread(cold));
    println!("{:<26} {}", "suivants", spread(warm));
    println!("{:<26} {}", "après relecture (15 min)", spread(reloaded));
}
