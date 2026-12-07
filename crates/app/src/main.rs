//! Point d'entrée de Temps de Jeu.
//!
//! Un seul exécutable, deux processus (plan, research.md R2) : sans argument,
//! l'interface ; avec `--agent`, le suivi en arrière-plan, qui ne charge
//! jamais GPUI.

use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().skip(1).any(|arg| arg == "--agent") {
        return tdj_agent::run(env!("CARGO_PKG_VERSION"));
    }
    // L'interface lance l'agent s'il ne répond pas, depuis ce même exécutable.
    tdj_ui::run(|| {
        let exe = std::env::current_exe()?;
        tdj_platform::spawn::spawn_detached(&exe, ["--agent"])
    });
    ExitCode::SUCCESS
}
