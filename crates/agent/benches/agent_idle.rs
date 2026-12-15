//! Banc de sobriété de l'agent (SC-006, docs/perf/sobriete.md) : une heure
//! simulée, fenêtre fermée, avec un jeu ouvert puis sans jeu.
//!
//! `cargo bench -p tdj-agent --bench agent_idle -- [exécutions] [processus]`
//!
//! Les comptages sont les mêmes à chaque exécution (`tests/sobriety.rs` les
//! garde en CI) ; le processeur, lu dans `/proc`, n'est mesuré que sous
//! Linux : médiane, minimum et maximum.

#[path = "../tests/hour/mod.rs"]
mod hour;

use std::time::Duration;

use hour::{Report, Scenario};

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
        let reports: Vec<Report> = (0..runs)
            .map(|_| hour::play(scenario, background))
            .collect();
        let first = reports[0];
        let counts = |r: &Report| (r.polls, r.writing_polls, r.wal_frames, r.catalog_reads);
        assert!(
            reports.iter().all(|r| counts(r) == counts(&first)),
            "comptages différents d'une exécution à l'autre : {reports:?}"
        );

        println!("\nscénario {}", scenario.name());
        println!(
            "sondages {} ({} par minute), sondages qui écrivent {}, trames du journal {}, relectures des catalogues {}",
            first.polls,
            first.polls / 60,
            first.writing_polls,
            first.wal_frames,
            first.catalog_reads
        );
        // La mémoire gagnée n'a de sens qu'à la première heure : les
        // suivantes reprennent ce que la précédente a rendu.
        match first.rss_growth_kib {
            Some(kib) => println!("mémoire résidente gagnée pendant la première heure : {kib} Kio"),
            None => println!("mémoire résidente : non mesurée hors Linux"),
        }
        let Some(mut cpu) = reports
            .iter()
            .map(|r| r.cpu)
            .collect::<Option<Vec<Duration>>>()
        else {
            println!("processeur : non mesuré hors Linux");
            continue;
        };
        cpu.sort();
        let n = cpu.len();
        let median = (cpu[(n - 1) / 2] + cpu[n / 2]) / 2;
        let percent = |d: Duration| 100.0 * d.as_secs_f64() / 3600.0;
        let per_poll = |d: Duration| d.as_secs_f64() * 1e6 / f64::from(first.polls);
        println!(
            "{:<34} {:>10} {:>10} {:>10}",
            "processeur du sondage", "médiane", "min", "max"
        );
        println!(
            "{:<34} {:>10.4} {:>10.4} {:>10.4}",
            "% d'un cœur",
            percent(median),
            percent(cpu[0]),
            percent(cpu[n - 1])
        );
        println!(
            "{:<34} {:>10.1} {:>10.1} {:>10.1}",
            "µs par sondage",
            per_poll(median),
            per_poll(cpu[0]),
            per_poll(cpu[n - 1])
        );
    }
}
