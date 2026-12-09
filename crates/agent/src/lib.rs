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
use tdj_core::format::Lang;
use tdj_platform::ipc::{BindError, Endpoint, Server};
use tdj_store::Store;

use inbox::{Doorbell, Input};
use system::SystemAgent;
use tray::{Texts, Tray};

mod inbox;
mod ipc;
#[cfg(any(windows, target_os = "macos", test))]
mod popover;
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
    follow(agent, server, app_version, texts);
    Ok(())
}

/// Ce que fait la boucle d'une entrée.
#[derive(Debug, PartialEq)]
enum Flow {
    Continue,
    Stop,
    /// Clic sur l'icône, ici en pixels physiques : la boucle de `tao`, qui
    /// connaît les écrans, ouvre ou ferme le popover.
    #[cfg(any(windows, target_os = "macos"))]
    Popover(tray_icon::Rect),
}

/// L'agent en marche : un sondage, la publication de l'état, puis l'attente
/// des commandes de l'interface et du menu de l'icône jusqu'au sondage
/// suivant (`due`).
struct Running {
    agent: SystemAgent,
    server: Arc<Server>,
    service: ipc::Service,
    /// `None` sans zone de notification.
    tray: Option<Tray>,
    #[cfg(any(windows, target_os = "macos"))]
    popover: popover::Popover,
    due: Instant,
    stopped: bool,
}

impl Running {
    fn new(
        agent: SystemAgent,
        server: Arc<Server>,
        app_version: &'static str,
        doorbell: &Doorbell,
    ) -> Running {
        let service = ipc::Service::start(Arc::clone(&server), app_version, doorbell.clone());
        Running {
            agent,
            server,
            service,
            tray: None,
            #[cfg(any(windows, target_os = "macos"))]
            popover: popover::Popover::default(),
            due: Instant::now(),
            stopped: false,
        }
    }

    /// Pose l'icône, déjà à jour de l'état en direct.
    fn show_tray(&mut self, texts: Texts, doorbell: Doorbell) {
        self.tray = Tray::new(texts, doorbell);
        if let Some(tray) = &mut self.tray {
            tray.show(&self.agent.live());
        }
    }

    fn tick(&mut self) {
        let tick = self.agent.tick();
        let live = self.agent.live();
        if let Some(tray) = &mut self.tray {
            tray.show(&live);
        }
        let now = Instant::now();
        self.service.publish(live, tick.wrote, now);
        self.due = now + tick.next;
    }

    fn handle(&mut self, input: Input) -> Flow {
        let quit = match input {
            Input::Command(command) => {
                if let Some(reply) = command.answer() {
                    self.service.reply(command.from, reply);
                }
                command.is_quit()
            }
            Input::Quit => true,
            #[cfg(any(windows, target_os = "macos"))]
            Input::TrayClick(rect) => return Flow::Popover(rect),
        };
        if quit {
            self.stop();
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    /// Ouvre ou ferme le popover près de l'icône. Quand il s'ouvre trop
    /// lentement, le clic principal passe au menu natif, que `tray-icon`
    /// montre seul.
    #[cfg(any(windows, target_os = "macos"))]
    fn click(&mut self, anchor: popover::Anchor) {
        if self.popover.too_slow() {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => return report(format!("ouverture du popover : {e}")),
        };
        let playing = self.agent.live().current.is_some();
        self.popover.click(&exe, anchor, playing, Instant::now());
        if self.popover.too_slow()
            && let Some(tray) = &self.tray
        {
            tray.menu_on_left_click();
        }
    }

    /// Clôt les sessions sur leur vraie mesure et libère le socket, une seule
    /// fois.
    fn stop(&mut self) {
        if std::mem::replace(&mut self.stopped, true) {
            return;
        }
        self.agent.stop();
        self.service.close();
        self.server.release();
    }
}

/// Sans boucle d'événements à faire tourner, l'attente se fait sur la file
/// des entrées.
#[cfg(not(any(windows, target_os = "macos")))]
fn follow(agent: SystemAgent, server: Arc<Server>, app_version: &'static str, texts: Texts) {
    let (doorbell, inbox) = inbox::channel(|| {});
    let mut running = Running::new(agent, server, app_version, &doorbell);
    running.tick();
    // L'icône après le premier sondage : son inscription auprès de l'hôte
    // de la zone de notification peut se faire attendre à l'ouverture de
    // session.
    running.show_tray(texts, doorbell);
    loop {
        while let Some(input) = inbox.wait(running.due.saturating_duration_since(Instant::now())) {
            if running.handle(input) == Flow::Stop {
                return;
            }
        }
        running.tick();
    }
}

/// Sous Windows et macOS, l'icône vit dans la boucle d'événements de `tao`,
/// sur le fil principal ; sous macOS, `NSWorkspace` n'y met à jour le
/// premier plan et n'y rend la veille que sous elle. Les entrées la
/// réveillent par un événement vide.
#[cfg(any(windows, target_os = "macos"))]
fn follow(agent: SystemAgent, server: Arc<Server>, app_version: &'static str, texts: Texts) {
    use tao::event::{Event, StartCause};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::platform::run_return::EventLoopExtRunReturn as _;

    let mut event_loop = EventLoopBuilder::<()>::with_user_event().build();
    // Ni Dock ni menu d'app, l'agent ne prend pas le premier plan en
    // démarrant, et l'App Nap ne retarde pas ses sondages : un sondage
    // en retard passerait pour une mise en veille et couperait les sessions.
    #[cfg(target_os = "macos")]
    let _on_time = {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS as _};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
        event_loop.set_activate_ignoring_other_apps(false);
        tdj_platform::macos::Activity::begin("Suivi du temps de jeu")
    };
    let proxy = event_loop.create_proxy();
    let (doorbell, inbox) = inbox::channel(move || {
        let _ = proxy.send_event(());
    });
    let mut running = Running::new(agent, server, app_version, &doorbell);
    let mut tray = Some((texts, doorbell));
    event_loop.run_return(move |event, target, control_flow| match event {
        // L'icône se pose une fois la boucle lancée.
        Event::NewEvents(StartCause::Init) => {
            if let Some((texts, doorbell)) = tray.take() {
                running.show_tray(texts, doorbell);
            }
        }
        // Lancer l'app quand l'agent tourne déjà peut réveiller l'agent
        // plutôt qu'ouvrir une fenêtre (macOS).
        Event::Reopen { .. } => tray::open_app(),
        Event::MainEventsCleared => {
            if Instant::now() >= running.due {
                running.tick();
            }
            while let Some(input) = inbox.take() {
                match running.handle(input) {
                    Flow::Continue => {}
                    Flow::Stop => {
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                    Flow::Popover(rect) => running.click(anchor(rect, target)),
                }
            }
            *control_flow = ControlFlow::WaitUntil(running.due);
        }
        // Fermeture de session ou arrêt de l'ordinateur : le système met fin
        // à la boucle, les sessions se closent sur leur vraie mesure.
        Event::LoopDestroyed => running.stop(),
        _ => {}
    });
}

/// L'icône en pixels logiques, ceux du popover, d'après l'écran qui la porte.
#[cfg(any(windows, target_os = "macos"))]
fn anchor(
    rect: tray_icon::Rect,
    target: &tao::event_loop::EventLoopWindowTarget<()>,
) -> popover::Anchor {
    let monitors: Vec<popover::Monitor> = target
        .available_monitors()
        .map(|m| popover::Monitor {
            x: f64::from(m.position().x),
            y: f64::from(m.position().y),
            width: f64::from(m.size().width),
            height: f64::from(m.size().height),
            scale: m.scale_factor(),
        })
        .collect();
    popover::Anchor::of(
        rect.position.x,
        rect.position.y,
        f64::from(rect.size.width),
        f64::from(rect.size.height),
        &monitors,
    )
}
