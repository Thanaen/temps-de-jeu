//! Agent de Temps de Jeu (research.md R2) : `temps-de-jeu --agent`.
//!
//! Il tient le socket local, qui fait de lui l'instance unique, sonde les
//! processus, classe les programmes, suit les sessions, les écrit en base,
//! pousse l'état en direct à l'interface connectée et tient l'icône de la
//! zone de notification.

use std::fmt::Display;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use jiff::tz::TimeZone;
use tdj_core::clock::Clock;
use tdj_core::format::Lang;
use tdj_core::platform::{ActivitySource, Autostart, ForegroundSource, PowerEvents, ProcessSource};
use tdj_platform::ipc::{BindError, Endpoint, Server};
use tdj_store::Store;

use inbox::{Doorbell, Input};
use tray::{Texts, Tray};

mod inbox;
mod ipc;
mod recognize;
mod run;
mod system;
mod tray;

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

/// Ouvre la base et les sources du système, puis suit sur le fil appelant :
/// les sources du système n'en sortent pas.
fn track(server: Arc<Server>, app_version: &'static str) -> Result<(), String> {
    let store = Store::open(&tdj_store::database_path().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let (probe, autostart) = system::sources()?;
    let catalogs: Vec<Box<dyn tdj_launchers::LauncherCatalog>> =
        vec![Box::new(tdj_launchers::steam::Steam::system())];
    let agent = Agent::start(probe, autostart, store, catalogs, TimeZone::system())
        .map_err(|e| e.to_string())?;
    let texts = Texts::new(Lang::from_tag(&tdj_platform::regional_settings().language));
    Running {
        agent,
        server,
        service: None,
        tray: None,
        due: Instant::now(),
    }
    .follow(app_version, texts);
    Ok(())
}

/// Ce que fait la boucle d'une entrée.
#[derive(Debug, PartialEq, Eq)]
enum Flow {
    Continue,
    Stop,
}

/// L'agent en marche : un sondage, la publication de l'état, puis l'attente
/// des commandes de l'interface et du menu de l'icône jusqu'au sondage
/// suivant (`due`).
struct Running<C, P, F, A, W, S> {
    agent: Agent<C, P, F, A, W, S>,
    server: Arc<Server>,
    service: Option<ipc::Service>,
    tray: Option<Tray>,
    due: Instant,
}

impl<C, P, F, A, W, S> Running<C, P, F, A, W, S>
where
    C: Clock,
    P: ProcessSource,
    F: ForegroundSource,
    A: ActivitySource,
    W: PowerEvents,
    S: Autostart,
{
    fn start(&mut self, app_version: &'static str, doorbell: &Doorbell) {
        self.service = Some(ipc::Service::start(
            Arc::clone(&self.server),
            app_version,
            doorbell.clone(),
        ));
    }

    fn tick(&mut self) {
        let tick = self.agent.tick();
        let live = self.agent.live();
        if let Some(tray) = &mut self.tray {
            tray.show(&live);
        }
        let now = Instant::now();
        if let Some(service) = &mut self.service {
            service.publish(live, tick.wrote, now);
        }
        self.due = now + tick.next;
    }

    /// `quit`, de l'interface ou du menu, clôt les sessions et libère le
    /// socket.
    fn handle(&mut self, input: Input) -> Flow {
        let quit = match input {
            Input::Command(command) => {
                if let (Some(reply), Some(service)) = (command.answer(), &self.service) {
                    service.reply(command.from, reply);
                }
                command.is_quit()
            }
            Input::Quit => true,
        };
        if !quit {
            return Flow::Continue;
        }
        self.agent.stop();
        if let Some(service) = &self.service {
            service.close();
        }
        self.server.release();
        Flow::Stop
    }

    /// Sert les entrées déjà là.
    #[cfg(any(windows, target_os = "macos"))]
    fn drain(&mut self, inbox: &inbox::Inbox) -> Flow {
        while let Some(input) = inbox.take() {
            if self.handle(input) == Flow::Stop {
                return Flow::Stop;
            }
        }
        Flow::Continue
    }

    /// Sans boucle d'événements à faire tourner, l'attente se fait sur la file
    /// des entrées.
    #[cfg(not(any(windows, target_os = "macos")))]
    fn follow(mut self, app_version: &'static str, texts: Texts) {
        let (doorbell, inbox) = inbox::channel(|| {});
        self.start(app_version, &doorbell);
        self.tray = Tray::new(texts, doorbell);
        loop {
            self.tick();
            while let Some(input) = inbox.wait(self.due.saturating_duration_since(Instant::now())) {
                if self.handle(input) == Flow::Stop {
                    return;
                }
            }
        }
    }

    /// Sous Windows et macOS, l'icône vit dans la boucle d'événements de
    /// `tao`, sur le fil principal ; sous macOS, `NSWorkspace` n'y met à
    /// jour le premier plan et n'y rend la veille que sous elle. Les entrées
    /// la réveillent par un événement vide.
    #[cfg(any(windows, target_os = "macos"))]
    fn follow(mut self, app_version: &'static str, texts: Texts) {
        use tao::event::{Event, StartCause};
        use tao::event_loop::{ControlFlow, EventLoopBuilder};
        use tao::platform::run_return::EventLoopExtRunReturn as _;

        let mut event_loop = EventLoopBuilder::<()>::with_user_event().build();
        // Ni icône dans le Dock ni menu d'app : l'agent n'a que celle de la
        // barre des menus.
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS as _};
            event_loop.set_activation_policy(ActivationPolicy::Accessory);
        }
        let proxy = event_loop.create_proxy();
        let (doorbell, inbox) = inbox::channel(move || {
            let _ = proxy.send_event(());
        });
        self.start(app_version, &doorbell);
        let mut tray = Some((texts, doorbell));
        event_loop.run_return(move |event, _, control_flow| {
            match event {
                // L'icône se pose une fois la boucle lancée.
                Event::NewEvents(StartCause::Init) => {
                    if let Some((texts, doorbell)) = tray.take() {
                        self.tray = Tray::new(texts, doorbell);
                    }
                }
                Event::MainEventsCleared => {
                    if Instant::now() >= self.due {
                        self.tick();
                    }
                    if self.drain(&inbox) == Flow::Stop {
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                    *control_flow = ControlFlow::WaitUntil(self.due);
                }
                _ => {}
            }
        });
    }
}
