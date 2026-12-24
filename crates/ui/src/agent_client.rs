//! Côté interface du socket local (T015, T016, contracts/ipc.md).
//!
//! L'interface se connecte à l'agent ; si personne ne répond, elle le lance
//! et réessaie pendant 2 secondes (research.md R2). Si la liaison se perd
//! ensuite, elle retente de se connecter, sans relancer l'agent, à un
//! intervalle qui s'allonge jusqu'à 10 secondes.

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use async_channel::Sender;
use tdj_core::protocol::{AgentMessage, Hello, Outcome, PROTOCOL_VERSION, UiMessage};
use tdj_platform::ipc::{Connection, Endpoint};

use crate::feed::{FeedEvent, Loss};

/// Temps laissé à un agent qu'on vient de lancer pour ouvrir son socket.
pub const LAUNCH_WAIT: Duration = Duration::from_secs(2);

/// Connexion établie avec un agent du même protocole.
pub struct AgentLink {
    pub connection: Connection,
    pub agent: Hello,
}

impl AgentLink {
    /// Lit l'agent jusqu'à la fermeture du socket, et poste ce qui intéresse
    /// l'état en direct. Un message illisible est journalisé et ignoré : le
    /// suivant peut l'être, et l'agent n'est pas arrêté pour autant. La
    /// fermeture est postée en dernier. Rend `false` si plus personne
    /// n'écoute `events`.
    pub fn forward(self, events: &Sender<FeedEvent>) -> bool {
        // L'écriture reste ouverte : la fermer couperait la connexion.
        let (mut inbox, _outbox) = self.connection.split();
        loop {
            match inbox.recv::<AgentMessage>() {
                Ok(Some(message)) => {
                    if let Some(event) = FeedEvent::of(message)
                        && events.send_blocking(event).is_err()
                    {
                        return false;
                    }
                }
                Ok(None) => break,
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    eprintln!("temps-de-jeu : message de l'agent illisible : {e}");
                }
                Err(e) => {
                    eprintln!("temps-de-jeu : lecture de l'agent : {e}");
                    break;
                }
            }
        }
        events
            .send_blocking(FeedEvent::Closed(Loss::AgentGone))
            .is_ok()
    }
}

/// Intervalle entre deux tentatives de connexion après une perte : il double
/// de `first` (non nul) à `max`, et repart de `first` après une liaison qui
/// a tenu au moins `max`.
#[derive(Debug, Clone, Copy)]
pub struct Retry {
    pub first: Duration,
    pub max: Duration,
}

impl Retry {
    pub const DEFAULT: Retry = Retry {
        first: Duration::from_secs(1),
        max: Duration::from_secs(10),
    };
}

/// Rejoint l'agent (en le lançant avec `launch` s'il ne répond pas), puis
/// poste son état dans `events`. À lancer dans son fil : il ne rend la main
/// que quand plus personne n'écoute `events`, si l'agent parle un autre
/// protocole, ou tout de suite si le dossier de données est introuvable.
pub fn run(launch: impl FnOnce() -> io::Result<()>, app_version: &str, events: &Sender<FeedEvent>) {
    match tdj_store::data_dir() {
        Ok(dir) => {
            let endpoint = Endpoint::for_current_user(&dir);
            follow(&endpoint, app_version, launch, events, Retry::DEFAULT);
        }
        Err(e) => {
            eprintln!("temps-de-jeu : {e}");
            let _ = events.send_blocking(FeedEvent::Closed(Loss::AgentGone));
        }
    }
}

/// La boucle de [`run`] sur `endpoint`. Une perte n'est postée qu'une fois :
/// les tentatives suivantes restent silencieuses jusqu'à la reconnexion, qui
/// poste `DataChanged` (l'agent a pu écrire pendant la coupure).
pub fn follow(
    endpoint: &Endpoint,
    app_version: &str,
    launch: impl FnOnce() -> io::Result<()>,
    events: &Sender<FeedEvent>,
    retry: Retry,
) {
    let mut linked = connect_or_launch(endpoint, app_version, launch, LAUNCH_WAIT);
    let mut lost = false;
    let mut delay = retry.first;
    loop {
        match linked {
            Ok(link) => {
                if lost && events.send_blocking(FeedEvent::DataChanged).is_err() {
                    return;
                }
                let linked_at = Instant::now();
                if !link.forward(events) {
                    return;
                }
                lost = true;
                // Un agent qui accepte puis ferme aussitôt (il s'arrête) ne
                // remet pas l'intervalle à sa plus courte valeur.
                if linked_at.elapsed() >= retry.max {
                    delay = retry.first;
                }
            }
            Err(LinkError::ProtocolMismatch(agent)) => {
                eprintln!("temps-de-jeu : {}", LinkError::ProtocolMismatch(agent));
                let _ = events.send_blocking(FeedEvent::Closed(Loss::ProtocolMismatch));
                return;
            }
            Err(e) if !lost => {
                eprintln!("temps-de-jeu : {e}");
                if events
                    .send_blocking(FeedEvent::Closed(Loss::AgentGone))
                    .is_err()
                {
                    return;
                }
                lost = true;
            }
            Err(_) => {}
        }
        if events.is_closed() {
            return;
        }
        thread::sleep(delay);
        delay = (delay * 2).min(retry.max);
        linked = Connection::connect(endpoint)
            .map_err(LinkError::Unreachable)
            .and_then(|connection| handshake(connection, app_version));
    }
}

/// Rejoint l'agent de l'utilisateur, en le lançant avec `launch` s'il ne
/// répond pas, puis le laisse. Une interface lancée alors qu'une autre tient
/// la fenêtre relance ainsi le suivi arrêté (FR-016) ; la fenêtre le rejoint
/// à sa prochaine tentative.
pub fn wake(launch: impl FnOnce() -> io::Result<()>, app_version: &str) {
    let woken = tdj_store::data_dir()
        .map_err(|e| e.to_string())
        .and_then(|dir| {
            let endpoint = Endpoint::for_current_user(&dir);
            connect_or_launch(&endpoint, app_version, launch, LAUNCH_WAIT)
                .map_err(|e| e.to_string())
        });
    if let Err(e) = woken {
        eprintln!("temps-de-jeu : {e}");
    }
}

/// [`quit`] sur l'agent de l'utilisateur, en lui laissant une seconde.
pub fn stop_agent(app_version: &str) -> Result<(), String> {
    let dir = tdj_store::data_dir().map_err(|e| e.to_string())?;
    let endpoint = Endpoint::for_current_user(&dir);
    quit(&endpoint, app_version, Duration::from_secs(1)).map_err(|e| e.to_string())
}

/// « Quitter et arrêter le suivi » : demande à l'agent de s'arrêter, et
/// attend sa réponse au plus `wait`. Partir sans réponse pourrait couper la
/// commande en route (tubes nommés sous Windows). La version du protocole ne
/// compte pas : un agent d'une autre version accepte encore `quit`
/// (contracts/ipc.md), et la fermeture du socket vaut réponse.
pub fn quit(endpoint: &Endpoint, app_version: &str, wait: Duration) -> Result<(), LinkError> {
    let quit = UiMessage::Quit { request_id: 1 };
    exchange(endpoint, app_version, quit, Versions::Any, wait).map(|_| ())
}

/// Une commande à l'agent, et sa réponse, le tout au plus `wait`. Un agent
/// d'une autre version du protocole ne la comprendrait pas.
pub fn ask(
    endpoint: &Endpoint,
    app_version: &str,
    message: UiMessage,
    wait: Duration,
) -> Result<Outcome, LinkError> {
    exchange(endpoint, app_version, message, Versions::Same, wait)?.ok_or_else(|| {
        let closed = io::Error::new(io::ErrorKind::UnexpectedEof, "l'agent n'a pas répondu");
        LinkError::Unreachable(closed)
    })
}

/// Les agents à qui une commande peut partir.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Versions {
    /// Seulement ceux du même protocole.
    Same,
    /// Tous : `quit` garde sa forme d'une version à l'autre.
    Any,
}

/// Envoie `message` sur une connexion à part, le fil de l'état en direct
/// n'écrivant pas, et attend la réponse. `None` : l'agent a fermé le socket
/// sans répondre.
fn exchange(
    endpoint: &Endpoint,
    app_version: &str,
    message: UiMessage,
    versions: Versions,
    wait: Duration,
) -> Result<Option<Outcome>, LinkError> {
    let (done, answered) = std::sync::mpsc::channel();
    let (endpoint, app_version) = (endpoint.clone(), app_version.to_owned());
    thread::spawn(move || {
        let asked = (|| {
            let mut connection = Connection::connect(&endpoint).map_err(LinkError::Unreachable)?;
            let agent = connection
                .hello::<AgentMessage>(&Hello::current(&app_version))
                .map_err(LinkError::Handshake)?;
            if versions == Versions::Same && agent.protocol != PROTOCOL_VERSION {
                return Err(LinkError::ProtocolMismatch(agent));
            }
            connection.send(&message).map_err(LinkError::Handshake)?;
            // L'état en direct peut passer avant la réponse.
            while let Ok(Some(message)) = connection.recv::<AgentMessage>() {
                if let AgentMessage::Result(result) = message {
                    return Ok(Some(result.outcome));
                }
            }
            Ok(None)
        })();
        let _ = done.send(asked);
    });
    answered.recv_timeout(wait).unwrap_or_else(|_| {
        let late = io::Error::new(io::ErrorKind::TimedOut, "pas de réponse de l'agent");
        Err(LinkError::Unreachable(late))
    })
}

#[derive(Debug)]
pub enum LinkError {
    /// Le lancement de l'agent a échoué.
    Launch(io::Error),
    /// Personne ne répond, même après le lancement.
    Unreachable(io::Error),
    /// La connexion s'est faite, mais pas l'échange initial.
    Handshake(io::Error),
    /// L'agent parle une autre version du protocole : il faut redémarrer
    /// l'app (contracts/ipc.md). L'agent, lui, continue de suivre.
    ProtocolMismatch(Hello),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkError::Launch(e) => write!(f, "lancement de l'agent : {e}"),
            LinkError::Unreachable(e) => write!(f, "agent injoignable : {e}"),
            LinkError::Handshake(e) => write!(f, "échange initial avec l'agent : {e}"),
            LinkError::ProtocolMismatch(agent) => write!(
                f,
                "agent {} au protocole {}, interface au protocole {PROTOCOL_VERSION}",
                agent.app_version, agent.protocol
            ),
        }
    }
}

impl std::error::Error for LinkError {}

/// Se connecte à l'agent, en le lançant avec `launch` s'il ne répond pas.
pub fn connect_or_launch(
    endpoint: &Endpoint,
    app_version: &str,
    launch: impl FnOnce() -> io::Result<()>,
    wait: Duration,
) -> Result<AgentLink, LinkError> {
    let connection = match Connection::connect(endpoint) {
        Ok(connection) => connection,
        Err(_) => {
            launch().map_err(LinkError::Launch)?;
            retry_connect(endpoint, wait)?
        }
    };
    handshake(connection, app_version)
}

fn retry_connect(endpoint: &Endpoint, wait: Duration) -> Result<Connection, LinkError> {
    let deadline = Instant::now() + wait;
    loop {
        match Connection::connect(endpoint) {
            Ok(connection) => return Ok(connection),
            Err(e) if Instant::now() >= deadline => return Err(LinkError::Unreachable(e)),
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn handshake(mut connection: Connection, app_version: &str) -> Result<AgentLink, LinkError> {
    let agent = connection
        .hello::<AgentMessage>(&Hello::current(app_version))
        .map_err(LinkError::Handshake)?;
    if agent.protocol != PROTOCOL_VERSION {
        return Err(LinkError::ProtocolMismatch(agent));
    }
    Ok(AgentLink { connection, agent })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use tdj_core::model::{GameId, Precision};
    use tdj_core::platform::AutostartState;
    use tdj_core::protocol::Live;
    use tdj_platform::ipc::Server;

    use super::*;

    fn endpoint(dir: &tempfile::TempDir, name: &str) -> Endpoint {
        if cfg!(windows) {
            Endpoint::new(format!(
                r"\\.\pipe\tdj-ui-test-{}-{name}",
                std::process::id()
            ))
        } else {
            Endpoint::new(dir.path().join(format!("{name}.sock")))
        }
    }

    /// Agent minimal : accepte une connexion et répond au `hello`.
    fn fake_agent(server: Server, protocol: u32) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let hello = Hello {
                protocol,
                app_version: "agent".into(),
            };
            let _ = conn.hello::<UiMessage>(&hello);
        })
    }

    #[test]
    fn running_agent_is_not_launched_again() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "running");
        let agent = fake_agent(Server::bind(&endpoint).unwrap(), PROTOCOL_VERSION);
        let link =
            connect_or_launch(&endpoint, "ui", || panic!("pas de lancement"), LAUNCH_WAIT).unwrap();
        assert_eq!(link.agent.app_version, "agent");
        agent.join().unwrap();
    }

    #[test]
    fn absent_agent_is_launched_then_reached() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "absent");
        let (started_tx, started_rx) = mpsc::channel();
        let launch_endpoint = endpoint.clone();
        let launch = move || {
            // Comme un vrai agent : il ouvre son socket un peu plus tard.
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(200));
                let server = Server::bind(&launch_endpoint).unwrap();
                started_tx
                    .send(fake_agent(server, PROTOCOL_VERSION))
                    .unwrap();
            });
            Ok(())
        };
        let link = connect_or_launch(&endpoint, "ui", launch, LAUNCH_WAIT).unwrap();
        assert_eq!(link.agent.protocol, PROTOCOL_VERSION);
        started_rx.recv().unwrap().join().unwrap();
    }

    #[test]
    fn silent_agent_gives_up_after_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "silent");
        let started = Instant::now();
        let result = connect_or_launch(&endpoint, "ui", || Ok(()), Duration::from_millis(300));
        assert!(matches!(result, Err(LinkError::Unreachable(_))));
        assert!(started.elapsed() >= Duration::from_millis(300));
    }

    #[test]
    fn failed_launch_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "unlaunchable");
        let result = connect_or_launch(
            &endpoint,
            "ui",
            || Err(io::ErrorKind::NotFound.into()),
            LAUNCH_WAIT,
        );
        assert!(matches!(result, Err(LinkError::Launch(_))));
    }

    #[test]
    fn other_protocol_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "mismatch");
        let agent = fake_agent(Server::bind(&endpoint).unwrap(), PROTOCOL_VERSION + 1);
        let result = connect_or_launch(&endpoint, "ui", || panic!("pas de lancement"), LAUNCH_WAIT);
        assert!(
            matches!(result, Err(LinkError::ProtocolMismatch(h)) if h.protocol == PROTOCOL_VERSION + 1)
        );
        agent.join().unwrap();
    }

    #[test]
    fn quit_asks_the_agent_and_waits_for_its_answer() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "quit");
        let server = Server::bind(&endpoint).unwrap();
        let (asked_tx, asked) = mpsc::channel();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let hello = Hello {
                protocol: PROTOCOL_VERSION,
                app_version: "agent".into(),
            };
            conn.hello::<UiMessage>(&hello).unwrap();
            conn.send(&AgentMessage::Live(live(0))).unwrap();
            let command = conn.recv::<UiMessage>().unwrap().unwrap();
            let UiMessage::Quit { request_id } = command else {
                panic!("attendu : quit, reçu {command:?}");
            };
            // La réponse tarde : `quit` l'attend.
            thread::sleep(Duration::from_millis(100));
            asked_tx.send(Instant::now()).unwrap();
            conn.send(&AgentMessage::Result(tdj_core::protocol::CommandResult {
                request_id,
                outcome: tdj_core::protocol::Outcome::Done { undo: None },
            }))
            .unwrap();
        });
        quit(&endpoint, "ui", Duration::from_secs(5)).unwrap();
        let answered = asked.try_recv().expect("rendu avant la réponse");
        assert!(answered <= Instant::now());
        agent.join().unwrap();
    }

    #[test]
    fn ask_returns_the_agent_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "ask");
        let server = Server::bind(&endpoint).unwrap();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let hello = Hello {
                protocol: PROTOCOL_VERSION,
                app_version: "agent".into(),
            };
            conn.hello::<UiMessage>(&hello).unwrap();
            conn.send(&AgentMessage::Live(live(0))).unwrap();
            let command = conn.recv::<UiMessage>().unwrap().unwrap();
            assert!(
                matches!(command, UiMessage::SetSetting { .. }),
                "{command:?}"
            );
            conn.send(&AgentMessage::Result(tdj_core::protocol::CommandResult {
                request_id: 4,
                outcome: Outcome::Failed(tdj_core::protocol::ErrorCode::Invalid),
            }))
            .unwrap();
        });
        let message = tdj_core::protocol::Setting::InternetAccess(false).message(4);
        let outcome = ask(&endpoint, "ui", message, Duration::from_secs(5)).unwrap();
        assert_eq!(
            outcome,
            Outcome::Failed(tdj_core::protocol::ErrorCode::Invalid)
        );
        agent.join().unwrap();
    }

    #[test]
    fn ask_sends_nothing_to_an_agent_of_another_protocol() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "askother");
        let server = Server::bind(&endpoint).unwrap();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let hello = Hello {
                protocol: PROTOCOL_VERSION + 1,
                app_version: "agent".into(),
            };
            conn.hello::<UiMessage>(&hello).unwrap();
            conn.recv::<UiMessage>().ok().flatten()
        });
        let message = tdj_core::protocol::Setting::InternetAccess(false).message(1);
        assert!(matches!(
            ask(&endpoint, "ui", message, Duration::from_secs(5)),
            Err(LinkError::ProtocolMismatch(_))
        ));
        assert_eq!(agent.join().unwrap(), None);
    }

    #[test]
    fn quit_without_an_agent_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "noquit");
        assert!(matches!(
            quit(&endpoint, "ui", Duration::from_secs(1)),
            Err(LinkError::Unreachable(_))
        ));
    }

    /// Agent qui accepte une connexion, envoie un `live`, puis s'en va.
    fn short_lived_agent(endpoint: &Endpoint, today_active_ms: i64) -> thread::JoinHandle<()> {
        let server = Server::bind(endpoint).unwrap();
        thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let hello = Hello {
                protocol: PROTOCOL_VERSION,
                app_version: "agent".into(),
            };
            conn.hello::<UiMessage>(&hello).unwrap();
            conn.send(&AgentMessage::Live(live(today_active_ms)))
                .unwrap();
        })
    }

    /// Le prochain événement, ou un échec au bout de 10 s plutôt qu'un test
    /// qui ne finit jamais.
    fn next_event(inbox: &async_channel::Receiver<FeedEvent>) -> FeedEvent {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(event) = inbox.try_recv() {
                return event;
            }
            assert!(Instant::now() < deadline, "aucun événement en 10 s");
            thread::sleep(Duration::from_millis(5));
        }
    }

    const QUICK: Retry = Retry {
        first: Duration::from_millis(20),
        max: Duration::from_millis(80),
    };

    #[test]
    fn a_lost_agent_is_reached_again_when_it_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "comeback");
        let first = short_lived_agent(&endpoint, 1_000);
        let (events, inbox) = async_channel::unbounded();
        let follower = {
            let endpoint = endpoint.clone();
            thread::spawn(move || {
                follow(
                    &endpoint,
                    "ui",
                    || panic!("pas de lancement"),
                    &events,
                    QUICK,
                );
            })
        };
        let next = || next_event(&inbox);
        assert!(matches!(next(), FeedEvent::Live(l) if l.today_active_ms == 1_000));
        assert!(matches!(next(), FeedEvent::Closed(Loss::AgentGone)));
        first.join().unwrap();
        // Plusieurs tentatives échouent sans rien poster, puis l'agent revient.
        thread::sleep(QUICK.max * 3);
        assert!(inbox.is_empty());
        let second = short_lived_agent(&endpoint, 2_000);
        assert!(matches!(next(), FeedEvent::DataChanged));
        assert!(matches!(next(), FeedEvent::Live(l) if l.today_active_ms == 2_000));
        assert!(matches!(next(), FeedEvent::Closed(Loss::AgentGone)));
        second.join().unwrap();
        // Plus personne n'écoute : le fil s'arrête.
        drop(inbox);
        follower.join().unwrap();
    }

    #[test]
    fn an_agent_absent_at_launch_is_reached_later_without_launching_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "late");
        let (events, inbox) = async_channel::unbounded();
        let follower = {
            let endpoint = endpoint.clone();
            thread::spawn(move || {
                // Un lancement qui ne fait rien : l'agent n'ouvre pas son socket à temps.
                follow(&endpoint, "ui", || Ok(()), &events, QUICK);
            })
        };
        assert!(matches!(
            next_event(&inbox),
            FeedEvent::Closed(Loss::AgentGone)
        ));
        let agent = short_lived_agent(&endpoint, 3_000);
        assert!(matches!(next_event(&inbox), FeedEvent::DataChanged));
        assert!(matches!(
            next_event(&inbox),
            FeedEvent::Live(l) if l.today_active_ms == 3_000
        ));
        agent.join().unwrap();
        drop(inbox);
        follower.join().unwrap();
    }

    fn live(today_active_ms: i64) -> Live {
        Live {
            now: 0,
            current: None,
            today_active_ms,
            unrecognized_pending: 0,
            precision: Precision::Full,
            autostart: AutostartState::Enabled,
            update_available: None,
            update_ready: false,
        }
    }

    #[test]
    fn an_unreadable_message_is_skipped_and_the_agent_is_still_read() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "garbled");
        let server = Server::bind(&endpoint).unwrap();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let hello = Hello {
                protocol: PROTOCOL_VERSION,
                app_version: "agent".into(),
            };
            conn.hello::<UiMessage>(&hello).unwrap();
            // Un message que l'interface ne comprend pas, puis deux qu'elle comprend.
            conn.send(&UiMessage::MarkGame {
                request_id: 1,
                program_id: tdj_core::model::ProgramId(1),
                game_id: Some(GameId(1)),
            })
            .unwrap();
            conn.send(&AgentMessage::Live(live(1_000))).unwrap();
            conn.send(&AgentMessage::DataChanged).unwrap();
        });
        let link =
            connect_or_launch(&endpoint, "ui", || panic!("pas de lancement"), LAUNCH_WAIT).unwrap();
        let (events, inbox) = async_channel::unbounded();
        assert!(link.forward(&events));
        agent.join().unwrap();
        let received: Vec<_> = std::iter::from_fn(|| inbox.try_recv().ok()).collect();
        assert!(
            matches!(
                received.as_slice(),
                [
                    FeedEvent::Live(l),
                    FeedEvent::DataChanged,
                    FeedEvent::Closed(Loss::AgentGone)
                ] if l.today_active_ms == 1_000
            ),
            "{received:?}"
        );
    }
}
