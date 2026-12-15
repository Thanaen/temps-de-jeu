//! Banc de sobriété de l'agent (SC-006, docs/perf/sobriete.md) : une heure
//! simulée, fenêtre fermée, avec un jeu ouvert puis sans jeu.
//!
//! `cargo bench -p tdj-agent --bench agent_idle -- [exécutions] [processus]`
//!
//! Pour chaque scénario : médiane, minimum et maximum des exécutions. Les
//! comptages (sondages, écritures, trames) sont les mêmes à chaque
//! exécution ; `tests/sobriety.rs` les garde en CI.

#[path = "../tests/hour/mod.rs"]
mod hour;

use hour::{Hour, Scenario};

/// Une ligne du tableau : ce qu'on lit d'une heure.
type Measure = fn(&Hour) -> f64;

fn main() {
    // `cargo bench` passe `--bench` au programme : seuls les nombres comptent.
    let mut numbers = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse::<u32>().ok());
    let runs = numbers.next().unwrap_or(5).max(1);
    let background = numbers.next().unwrap_or(300);

    println!(
        "Une heure simulée par exécution, {runs} exécutions, {background} processus en plus du jeu"
    );
    for scenario in [Scenario::Game, Scenario::Idle] {
        let hours: Vec<Hour> = (0..runs)
            .map(|_| hour::simulate(scenario, background))
            .collect();
        println!("\nscénario {}", scenario.name());
        println!(
            "{:<44} {:>10} {:>10} {:>10}",
            "mesure", "médiane", "min", "max"
        );
        let rows: [(&str, Measure); 6] = [
            ("CPU du sondage (% d'un cœur)", |h| {
                100.0 * h.cpu.as_secs_f64() / 3600.0
            }),
            ("CPU par sondage (µs)", |h| {
                h.cpu.as_secs_f64() * 1e6 / f64::from(h.polls)
            }),
            ("réveils de la boucle par minute", |h| {
                f64::from(h.polls) / 60.0
            }),
            ("sondages qui écrivent en base", |h| {
                f64::from(h.writing_polls)
            }),
            ("trames du journal de la base", |h| h.wal_frames as f64),
            ("mémoire résidente gagnée (Kio)", |h| {
                h.rss_growth_kib.map_or(f64::NAN, |k| k as f64)
            }),
        ];
        for (name, measure) in rows {
            let mut values: Vec<f64> = hours.iter().map(measure).collect();
            values.sort_by(f64::total_cmp);
            let n = values.len();
            let median = if n % 2 == 1 {
                values[n / 2]
            } else {
                (values[n / 2 - 1] + values[n / 2]) / 2.0
            };
            println!(
                "{name:<44} {median:>10.4} {:>10.4} {:>10.4}",
                values[0],
                values[n - 1]
            );
        }
    }
}
