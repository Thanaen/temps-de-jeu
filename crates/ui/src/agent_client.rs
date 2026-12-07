//! Côté interface du socket local (T015, T016, contracts/ipc.md).
//!
//! L'interface se connecte à l'agent ; si personne ne répond, elle le lance
//! et réessaie pendant 2 secondes (research.md R2).

use std::io;
use std::thread;
use std::time::{Duration, Instant};

use tdj_core::protocol::{AgentMessage, Hello, PROTOCOL_VERSION};
use tdj_platform::ipc::{Connection, Endpoint};

/// Temps laissé à un agent qu'on vient de lancer pour ouvrir son socket.
pub const LAUNCH_WAIT: Duration = Duration::from_secs(2);

/// Connexion établie avec un agent du même protocole.
pub struct AgentLink {
    pub connection: Connection,
    pub agent: Hello,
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

    use tdj_core::protocol::UiMessage;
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
}
