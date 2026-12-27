//! Point d'entrée de Temps de Jeu.
//!
//! Un seul exécutable, deux processus (plan, research.md R2) : sans argument,
//! l'interface ; avec `--agent`, le suivi en arrière-plan, qui ne charge
//! jamais GPUI. Avec `--popover`, l'interface réduite au popover de la zone
//! de notification, que l'agent lance au clic sur l'icône. Avec
//! `--steam-friends`, un relevé des amis de la partie en cours, que l'agent
//! lance lui aussi.

// Sans console sous Windows, hors build de débogage : l'interface et l'agent
// n'ont rien à y écrire.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

use tdj_platform::popover::PopoverArgs;
use tdj_platform::spawn::{AGENT_ARG, app_executable, spawn_detached};

fn main() -> ExitCode {
    // Avant tout : l'installeur et le désinstalleur lancent l'app pour leurs
    // étapes, qui finissent là.
    tdj_agent::run_install_hooks();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == AGENT_ARG) {
        return tdj_agent::run(tdj_core::VERSION);
    }
    // Un relevé des amis de la partie en cours, lancé par l'agent.
    if let Some(done) = tdj_agent::run_friends_reading(&args) {
        return done;
    }
    // Le popover de la zone de notification, lancé par l'agent au clic sur
    // l'icône.
    if let Some(popover) = PopoverArgs::parse(&args) {
        tdj_ui::run_popover(popover);
        return ExitCode::SUCCESS;
    }
    // L'interface lance l'agent s'il ne répond pas, depuis ce même exécutable.
    tdj_ui::run(|| spawn_detached(&app_executable()?, [AGENT_ARG]));
    ExitCode::SUCCESS
}
