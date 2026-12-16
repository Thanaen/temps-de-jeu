//! Banc de mémoire seulement (docs/perf/memoire-agent.md) : l'agent compilé
//! seul, sans l'interface, pour comparer sa mémoire résidente à celle de
//! `temps-de-jeu --agent`. À lancer par le banc, qui lui donne un dossier
//! jetable : seul, il s'inscrirait au démarrage de la session à la place de
//! l'app, et le clic sur l'icône relancerait un agent au lieu du popover.
//!
//! `cargo build --release -p tdj-agent --example agent-only`, puis
//! `TDJ_BENCH_BIN=target/release/examples/agent-only scripts/bench-agent.sh jeu 3 120 300`.

fn main() -> std::process::ExitCode {
    tdj_agent::run(env!("CARGO_PKG_VERSION"))
}
