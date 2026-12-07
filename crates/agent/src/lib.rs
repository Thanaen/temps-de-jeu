//! Agent de Temps de Jeu (research.md R2) : `temps-de-jeu --agent`.
//!
//! Pour l'instant il tient le socket local, qui fait de lui l'instance
//! unique, et répond à l'interface. Le suivi arrive avec le lot L12.

use std::process::ExitCode;

use tdj_platform::ipc::{BindError, Endpoint, Server};

mod ipc;

/// Point d'entrée de `temps-de-jeu --agent`.
pub fn run(app_version: &'static str) -> ExitCode {
    let endpoint = match tdj_store::data_dir() {
        Ok(dir) => Endpoint::for_current_user(&dir),
        Err(e) => {
            eprintln!("temps-de-jeu : {e}");
            return ExitCode::FAILURE;
        }
    };
    match Server::bind(&endpoint) {
        Ok(server) => {
            ipc::serve(&server, app_version);
            ExitCode::SUCCESS
        }
        // Instance unique : le premier agent continue, celui-ci s'efface.
        Err(BindError::AlreadyRunning) => {
            eprintln!("temps-de-jeu : un agent tourne déjà.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("temps-de-jeu : {e}");
            ExitCode::FAILURE
        }
    }
}
