//! Agent de Temps de Jeu (research.md R2) : `temps-de-jeu --agent`.
//!
//! Il tient le socket local, qui fait de lui l'instance unique, sonde les
//! processus, classe les programmes, suit les sessions, les écrit en base et
//! pousse l'état en direct à l'interface connectée.

use std::fmt::Display;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use jiff::tz::TimeZone;
use tdj_platform::ipc::{BindError, Endpoint, Server};
use tdj_store::Store;

mod ipc;
mod recognize;
mod run;
mod system;

pub use run::{Agent, Tick};

/// Dit une erreur sur la sortie d'erreur : l'agent n'a pas d'autre voie, et ne
/// s'arrête pas pour autant.
pub(crate) fn report(e: impl Display) {
    eprintln!("temps-de-jeu : {e}");
}

/// Point d'entrée de `temps-de-jeu --agent`.
pub fn run(app_version: &'static str) -> ExitCode {
    let endpoint = match tdj_store::data_dir() {
        Ok(dir) => Endpoint::for_current_user(&dir),
        Err(e) => {
            report(e);
            return ExitCode::FAILURE;
        }
    };
    match Server::bind(&endpoint) {
        Ok(server) => match track(Arc::new(server), app_version) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                report(e);
                ExitCode::FAILURE
            }
        },
        // Instance unique : le premier agent continue, celui-ci s'efface.
        Err(BindError::AlreadyRunning) => {
            report("un agent tourne déjà.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            report(e);
            ExitCode::FAILURE
        }
    }
}

/// La boucle de l'agent, sur le fil appelant : les sources du système n'en
/// sortent pas. Un sondage, la publication de l'état, puis l'attente des
/// commandes de l'interface jusqu'au sondage suivant. `quit` clôt les
/// sessions et rend la main.
fn track(server: Arc<Server>, app_version: &'static str) -> Result<(), String> {
    let store = Store::open(&tdj_store::database_path().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let (probe, autostart) = system::sources()?;
    let catalogs: Vec<Box<dyn tdj_launchers::LauncherCatalog>> =
        vec![Box::new(tdj_launchers::steam::Steam::system())];
    let mut agent = Agent::start(probe, autostart, store, catalogs, TimeZone::system())
        .map_err(|e| e.to_string())?;
    let mut service = ipc::Service::start(Arc::clone(&server), app_version);

    loop {
        let tick = agent.tick();
        service.publish(agent.live(), tick.wrote, Instant::now());
        let due = Instant::now() + tick.next;
        while let Some(command) = wait_for_command(&service, due) {
            if let Some(reply) = command.answer() {
                service.reply(command.from, reply);
            }
            if command.is_quit() {
                agent.stop();
                service.close();
                server.release();
                return Ok(());
            }
        }
    }
}

/// Attend la prochaine commande de l'interface jusqu'à `due`.
#[cfg(not(target_os = "macos"))]
fn wait_for_command(service: &ipc::Service, due: Instant) -> Option<ipc::Command> {
    service.next_command(due.saturating_duration_since(Instant::now()))
}

/// Sous macOS, `NSWorkspace` ne met à jour le premier plan et ne rend la
/// veille que sous la boucle d'événements du fil principal : on l'y laisse
/// tourner par tranches, entre deux lectures des commandes. Le lot L15 la
/// confiera à celle de `tao`.
#[cfg(target_os = "macos")]
fn wait_for_command(service: &ipc::Service, due: Instant) -> Option<ipc::Command> {
    use std::time::Duration;

    const SLICE: Duration = Duration::from_millis(100);
    loop {
        if let Some(command) = service.next_command(Duration::ZERO) {
            return Some(command);
        }
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        tdj_platform::macos::run_loop_for(left.min(SLICE));
    }
}
