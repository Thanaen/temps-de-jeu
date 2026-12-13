//! Banc du classement des programmes (docs/perf/classement.md) : ce que
//! coûte `Recognizer::key_for` pour les processus d'un bureau, au premier
//! sondage, aux sondages suivants et après une relecture des catalogues.
//!
//! `cargo test --release -p tdj-agent --lib recognize::tests::bench -- --ignored
//! --nocapture`. Variables : `TDJ_BENCH_PROCS` (processus, 400),
//! `TDJ_BENCH_IDENTITIES` (programmes distincts, 120), `TDJ_BENCH_GAMES`
//! (jeux installés, 300), `TDJ_BENCH_SIBLINGS` (fichiers voisins d'un
//! programme du système, 2 000), `TDJ_BENCH_RUNS` (exécutions, 11).

use std::time::Instant;

use super::*;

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
    let identities = var("TDJ_BENCH_IDENTITIES", 120).max(1);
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
    // Les processus des jeux installés, seuls suivis.
    let expected = (0..procs).filter(|pid| pid % identities < played).count();
    for run in 0..runs {
        let steam = FakeSteam::default();
        *steam.0.lock().unwrap() = installed.clone();
        let mut fx = Fixture::new(vec![Box::new(steam)]);
        let poll = |fx: &mut Fixture, mono: Duration| {
            let start = Instant::now();
            let keys = snapshot
                .iter()
                .filter_map(|info| fx.key_at(info, NO_FULLSCREEN, mono))
                .count();
            assert_eq!(keys, expected, "processus suivis");
            (start.elapsed().as_secs_f64() * 1e6, keys)
        };
        let (time, keys) = poll(&mut fx, Duration::ZERO);
        cold.push(time);
        warm.push(poll(&mut fx, Duration::from_secs(5)).0);
        // Quinze minutes plus tard : catalogues relus, programmes sans indice
        // réexaminés.
        let later = CATALOG_REFRESH + Duration::from_secs(5);
        let start = Instant::now();
        fx.recognizer.refresh_if_due(Monotonic(later));
        let refresh = start.elapsed().as_secs_f64() * 1e6;
        reloaded.push(refresh + poll(&mut fx, later).0);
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
