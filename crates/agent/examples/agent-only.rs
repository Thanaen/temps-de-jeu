//! Banc de mémoire seulement (docs/perf/memoire-agent.md) : l'agent compilé
//! seul, sans l'interface, pour comparer sa mémoire résidente à celle de
//! `temps-de-jeu --agent`. `TDJ_BENCH_BIN=…/examples/agent-only
//! scripts/bench-agent.sh jeu 3 120`.

fn main() -> std::process::ExitCode {
    tdj_agent::run(env!("CARGO_PKG_VERSION"))
}
