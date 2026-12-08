//! Côté interface du socket local (T015, T016, contracts/ipc.md).
//!
//! L'interface se connecte à l'agent ; si personne ne répond, elle le lance
//! et réessaie pendant 2 secondes (research.md R2).

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use async_channel::Sender;
use tdj_core::protocol::{AgentMessage, Hello, PROTOCOL_VERSION};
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
    /// fermeture est le dernier événement.
    pub fn forward(self, events: &Sender<FeedEvent>) {
        // L'écriture reste ouverte : la fermer couperait la connexion.
        let (mut inbox, _outbox) = self.connection.split();
        loop {
            match inbox.recv::<AgentMessage>() {
                Ok(Some(message)) => {
                    if let Some(event) = FeedEvent::of(message)
                        && events.send_blocking(event).is_err()
                    {
                        return;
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
        let _ = events.send_blocking(FeedEvent::Closed(Loss::AgentGone));
    }
}

/// Rejoint l'agent (en le lançant avec `launch` s'il ne répond pas), puis
/// poste son état dans `events` jusqu'à la fermeture. À lancer dans son fil.
pub fn run(launch: impl FnOnce() -> io::Result<()>, app_version: &str, events: &Sender<FeedEvent>) {
    let linked = tdj_store::data_dir()
        .map_err(|e| eprintln!("temps-de-jeu : {e}"))
        .map(|dir| {
            let endpoint = tdj_platform::ipc::Endpoint::for_current_user(&dir);
            connect_or_launch(&endpoint, app_version, launch, LAUNCH_WAIT)
        });
    match linked {
        Ok(Ok(link)) => return link.forward(events),
        Ok(Err(LinkError::ProtocolMismatch(agent))) => {
            eprintln!("temps-de-jeu : {}", LinkError::ProtocolMismatch(agent));
            let _ = events.send_blocking(FeedEvent::Closed(Loss::ProtocolMismatch));
            return;
        }
        Ok(Err(e)) => eprintln!("temps-de-jeu : {e}"),
        Err(()) => {}
    }
    let _ = events.send_blocking(FeedEvent::Closed(Loss::AgentGone));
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
    use tdj_core::protocol::{Live, UiMessage};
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

    fn live(today_active_ms: i64) -> Live {
        Live {
            now: 0,
            current: None,
            today_active_ms,
            unrecognized_pending: 0,
            precision: Precision::Full,
            autostart: AutostartState::Enabled,
            update_available: None,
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
        link.forward(&events);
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
