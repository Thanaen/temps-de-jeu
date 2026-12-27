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
use tdj_core::protocol::{AgentMessage, CommandResult, ErrorCode, Outcome, UiMessage};
use tdj_platform::ipc::{BindError, Endpoint, Server};
use tdj_store::Store;

use inbox::{Doorbell, Input};
use system::SystemAgent;
use tray::{Texts, Tray};

mod commands;
mod covers;
mod friends;
mod import;
mod inbox;
mod install;
mod ipc;
mod perso;
#[cfg(any(windows, target_os = "macos", test))]
mod popover;
mod recognize;
mod run;
mod system;
mod tray;
mod update;

pub use friends::run_reading as run_friends_reading;
/// Pour le banc de l'import du temps antérieur (docs/perf/import-temps.md).
#[doc(hidden)]
pub use import::prior_time_once;
pub use install::run_hooks as run_install_hooks;
pub use run::{Agent, Tick};

/// Dit une erreur sur la sortie d'erreur : l'agent n'a pas d'autre voie, et ne
/// s'arrête pas pour autant.
pub(crate) fn report(e: impl Display) {
    eprintln!("temps-de-jeu : {e}");
    perso::log(&e);
}

/// « Accès à Internet » (FR-036). Illisible, le réglage vaut coupé : pas de
/// requête sur un doute.
pub(crate) fn internet_access(store: &Store) -> bool {
    store
        .internet_access()
        .inspect_err(|e| report(format!("lecture de l'accès à Internet : {e}")))
        .unwrap_or(false)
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
    match perso::bind(&endpoint) {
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

/// La version que l'agent a lancé d'installer de lui-même : une installation
/// ratée relance l'ancienne version, qui recommencerait sans fin.
const INSTALL_TRIED: &str = "update_install_tried";

/// Ouvre la base et les sources du système, puis suit sur le fil appelant :
/// les sources du système n'en sortent pas.
fn track(server: Arc<Server>, app_version: &'static str) -> Result<(), String> {
    let store = Store::open(&tdj_store::database_path().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    system::settle_menu_entry(&store);
    let (probe, autostart) = system::sources()?;
    let catalogs = tdj_launchers::system_catalogs();
    let agent = Agent::start(probe, autostart, store, catalogs, TimeZone::system())
        .map_err(|e| e.to_string())?;
    let texts = Texts::new(Lang::from_tag(&tdj_platform::regional_settings().language));
    follow(agent, server, app_version, texts);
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
struct Running {
    agent: SystemAgent,
    server: Arc<Server>,
    service: ipc::Service,
    /// `None` sans zone de notification.
    tray: Option<Tray>,
    updates: update::Updates,
    /// `None` hors d'une copie que Velopack a installée.
    installer: Option<install::Installer>,
    /// `None` sans dossier de données où ranger les jaquettes.
    covers: Option<covers::Covers>,
    /// « Accès à Internet », relu à chaque sondage et à chaque réglage.
    online: bool,
    /// `None` hors du build perso installé (docs/perso.md).
    perso: Option<perso::Perso>,
    /// `None` hors de l'essai (specs/002-amis-de-jeu).
    friends: Option<friends::Friends>,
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
        let updates = update::Updates::new(agent.store(), app_version, update::Updates::relay());
        let covers = tdj_store::database_path()
            .inspect_err(|e| report(format!("jaquettes : {e}")))
            .ok()
            .map(|database| {
                let doorbell = doorbell.clone();
                covers::Covers::new(
                    agent.store(),
                    tdj_store::covers_dir(&database),
                    covers::Covers::sources(),
                )
                .chained(covers::PACE, move || {
                    doorbell.post(Input::Covers);
                })
            });
        let online = internet_access(agent.store());
        let installer = install::Installer::of_this_app();
        Running {
            agent,
            server,
            service,
            tray: None,
            updates,
            installer,
            covers,
            online,
            perso: perso::Perso::load(),
            friends: friends::Friends::of_this_app(),
            due: Instant::now(),
            stopped: false,
        }
    }

    /// Pose l'icône, déjà à jour de l'état en direct.
    fn show_tray(
        &mut self,
        texts: Texts,
        doorbell: Doorbell,
        #[cfg(any(windows, target_os = "macos"))] clicks: Doorbell<popover::Event>,
    ) {
        self.tray = Tray::new(
            texts,
            doorbell,
            #[cfg(any(windows, target_os = "macos"))]
            clicks,
        );
        let live = self.live();
        if let Some(tray) = &mut self.tray {
            tray.show(&live);
        }
    }

    fn tick(&mut self) {
        let tick = self.agent.tick();
        if let Some(friends) = &mut self.friends {
            self.agent.poll_friends(friends, Instant::now());
        }
        let now_ms = jiff::Timestamp::now().as_millisecond();
        self.online = internet_access(self.agent.store());
        self.updates.poll(self.agent.store(), now_ms);
        if let Some(perso) = &mut self.perso {
            perso.poll(self.agent.store(), self.online, Instant::now());
        }
        let online = self.online;
        if let Some(installer) = &mut self.installer {
            installer.set_online(online);
            // Pas de téléchargement lancé pendant une partie, à qui il
            // prendrait du réseau et du processeur.
            let available = self.updates.available();
            let available = available.filter(|_| !self.agent.in_session());
            installer.poll(available.as_deref(), Instant::now());
        }
        if tick.wrote
            && let Some(covers) = &mut self.covers
        {
            covers.look_again();
        }
        let named = self
            .covers
            .as_mut()
            .is_some_and(|covers| covers.poll(self.agent.store(), now_ms, online));
        if named {
            self.agent.reread_names();
        }
        self.publish(tick.wrote || named);
        self.due = Instant::now() + tick.next;
    }

    /// Une jaquette est arrivée entre deux sondages.
    fn covers_ready(&mut self) {
        let now_ms = jiff::Timestamp::now().as_millisecond();
        let (store, in_session) = (self.agent.store(), self.agent.in_session());
        let named = self
            .covers
            .as_mut()
            .is_some_and(|covers| covers.woken(store, now_ms, self.online, in_session));
        if named {
            self.agent.reread_names();
            self.publish(true);
        }
    }

    /// Donne l'état en direct à l'icône et à l'interface ; `wrote` : les
    /// écrans relisent la base.
    fn publish(&mut self, wrote: bool) {
        let live = self.live();
        if let Some(tray) = &mut self.tray {
            tray.show(&live);
        }
        self.service.publish(live, wrote, Instant::now());
    }

    /// Accès coupé, aucune mise à jour n'est signalée, même trouvée avant
    /// (FR-036).
    fn live(&self) -> tdj_core::protocol::Live {
        let update_available = self.updates.available().filter(|_| self.online);
        tdj_core::protocol::Live {
            update_ready: self.installable().is_some(),
            update_available,
            ..self.agent.live()
        }
    }

    /// La version annoncée, si elle est téléchargée et que rien n'empêche de
    /// l'installer : ni accès coupé (FR-036), ni session de jeu, que l'arrêt
    /// de l'agent couperait. Une version retirée depuis son téléchargement
    /// n'est plus annoncée, donc ne s'installe pas.
    fn installable(&self) -> Option<String> {
        let installer = self.installer.as_ref()?;
        self.updates
            .available()
            .filter(|version| self.online && !self.agent.in_session() && installer.ready(version))
    }

    /// « Installer la version X » : la fenêtre se ferme à la réponse,
    /// l'agent s'arrête, et Velopack rouvre la fenêtre.
    fn install_now(&self) -> Outcome {
        let Some(version) = self.installable() else {
            return Outcome::Failed(ErrorCode::Invalid);
        };
        match self.apply_update(&version, install::Restart::Window) {
            true => Outcome::Done { undo: None },
            false => Outcome::Failed(ErrorCode::Internal),
        }
    }

    fn apply_update(&self, version: &str, restart: install::Restart) -> bool {
        self.installer.as_ref().is_some_and(|installer| {
            installer
                .apply(version, restart)
                .inspect_err(|e| report(format!("installation de la mise à jour : {e}")))
                .is_ok()
        })
    }

    /// Personne ne se sert de l'app : la version téléchargée s'installe
    /// d'elle-même, une seule fois.
    fn install_unused(&mut self) -> Flow {
        let unused = !self.agent.in_session() && !self.service.watched();
        let quiet = self
            .installer
            .as_mut()
            .is_some_and(|installer| installer.quiet(unused, Instant::now()));
        let Some(version) = self.installable().filter(|_| quiet) else {
            return Flow::Continue;
        };
        let store = self.agent.store();
        // Une base qui ne retient pas l'essai laisserait recommencer sans fin.
        let first = store
            .app_state(INSTALL_TRIED)
            .is_ok_and(|tried| tried.as_deref() != Some(version.as_str()))
            && store.set_app_state(INSTALL_TRIED, &version).is_ok();
        if first && self.apply_update(&version, install::Restart::Agent) {
            self.stop();
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    /// Un réglage vient d'être écrit : la requête de jaquette en route voit
    /// l'accès coupé avant sa requête suivante, l'interface relit la base et
    /// l'avis de mise à jour suit, sans attendre le sondage. L'accès rendu
    /// avance le sondage, qui demande les jaquettes et les noms en attente.
    fn settings_changed(&mut self) {
        let was_online = self.online;
        self.online = internet_access(self.agent.store());
        if self.online && !was_online {
            self.due = Instant::now();
        }
        if let Some(covers) = &self.covers {
            covers.set_online(self.online);
        }
        if let Some(perso) = &self.perso {
            perso.set_online(self.online);
        }
        if let Some(installer) = &self.installer {
            installer.set_online(self.online);
        }
        self.publish(true);
    }

    fn handle(&mut self, input: Input) -> Flow {
        let quit = match input {
            Input::Command(command) => {
                let mut quit = command.is_quit();
                let result = match &command.message {
                    UiMessage::WipeAll { request_id, .. } => Some(CommandResult {
                        request_id: *request_id,
                        outcome: self.wipe_all(),
                    }),
                    UiMessage::InstallUpdate { request_id } => {
                        let outcome = self.install_now();
                        quit |= matches!(outcome, Outcome::Done { .. });
                        Some(CommandResult {
                            request_id: *request_id,
                            outcome,
                        })
                    }
                    message => self.agent.correct(message),
                };
                if let Some(result) = result {
                    if matches!(result.outcome, Outcome::Done { .. }) {
                        // Le sondage, avancé, ouvre ou clôt les sessions et
                        // dit aux écrans de relire la base.
                        self.due = Instant::now();
                    }
                    self.service
                        .reply(command.from, AgentMessage::Result(result));
                } else if let Some(reply) = commands::answer(&command.message, self.agent.store()) {
                    self.service.reply(command.from, reply);
                }
                if matches!(command.message, UiMessage::SetSetting { .. }) {
                    self.settings_changed();
                }
                quit
            }
            Input::Covers => {
                self.covers_ready();
                false
            }
            Input::Quit => true,
        };
        if quit {
            self.stop();
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    /// « Tout effacer » : la base, puis les jaquettes qu'elle ne cite plus.
    fn wipe_all(&mut self) -> Outcome {
        if let Err(e) = self.agent.wipe_all() {
            report(format!("tout effacer : {e}"));
            return Outcome::Failed(ErrorCode::Internal);
        }
        if let Some(covers) = &mut self.covers {
            covers.wiped(self.agent.store());
        }
        Outcome::Done { undo: None }
    }

    /// Après un sondage : la mise à jour qui attend son moment.
    fn update_self(&mut self) -> Flow {
        match self.update_perso() {
            Flow::Stop => Flow::Stop,
            Flow::Continue => self.install_unused(),
        }
    }

    /// Build perso : une nouvelle version attend et aucune session n'est
    /// ouverte. Le nouvel agent est lancé, celui-ci s'arrête.
    fn update_perso(&mut self) -> Flow {
        let agent = &self.agent;
        let restarted = self
            .perso
            .as_mut()
            .is_some_and(|perso| perso.restart(|| !agent.in_session()));
        if restarted {
            self.stop();
            Flow::Stop
        } else {
            Flow::Continue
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
        if running.update_self() == Flow::Stop {
            return;
        }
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
    // Le popover a sa propre file, qui réveille la même boucle : clics sur
    // l'icône et rapports des popovers lancés.
    let proxy = event_loop.create_proxy();
    let (clicks, popovers) = inbox::channel(move || {
        let _ = proxy.send_event(());
    });
    let exe = std::env::current_exe()
        .inspect_err(|e| report(format!("exécutable de l'app : {e}")))
        .ok();
    let mut launcher = popover::Launcher::new(exe, clicks.clone());
    let mut tray = Some((texts, doorbell, clicks));
    event_loop.run_return(move |event, target, control_flow| match event {
        // L'icône se pose une fois la boucle lancée.
        Event::NewEvents(StartCause::Init) => {
            if let Some((texts, doorbell, clicks)) = tray.take() {
                running.show_tray(texts, doorbell, clicks);
            }
        }
        // Lancer l'app quand l'agent tourne déjà peut réveiller l'agent
        // plutôt qu'ouvrir une fenêtre (macOS).
        Event::Reopen { .. } => tray::open_app(),
        Event::MainEventsCleared => {
            if Instant::now() >= running.due {
                running.tick();
                if running.update_self() == Flow::Stop {
                    *control_flow = ControlFlow::Exit;
                    return;
                }
                #[cfg(target_os = "macos")]
                if let Some(tray) = &mut running.tray {
                    tray.follow_voice_over();
                }
            }
            while let Some(event) = popovers.take() {
                match event {
                    popover::Event::Click(icon) => {
                        #[cfg(windows)]
                        let anchor =
                            Some(popover::desktop_anchor(icon, target.available_monitors()));
                        #[cfg(target_os = "macos")]
                        let anchor = {
                            // AppKit sait mieux où est l'icône, et sur quel écran.
                            let _ = (icon, target);
                            running.tray.as_ref().and_then(Tray::anchor)
                        };
                        let args = tdj_platform::popover::PopoverArgs {
                            anchor,
                            playing: running.live().current.is_some(),
                        };
                        launcher.click(args, Instant::now());
                    }
                    popover::Event::Report(done) => launcher.report(done),
                }
            }
            if let Some(tray) = &mut running.tray {
                tray.set_slow(launcher.native());
            }
            while let Some(input) = inbox.take() {
                if running.handle(input) == Flow::Stop {
                    *control_flow = ControlFlow::Exit;
                    return;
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
