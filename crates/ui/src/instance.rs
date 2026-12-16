//! Une seule fenêtre principale par utilisateur (contracts/ipc.md, « Fenêtre
//! principale »). La première interface tient le socket de la fenêtre ; une
//! interface lancée ensuite (menu de l'icône, popover, Dock, raccourci) lui
//! demande de se montrer, attend qu'elle l'ait fait, puis s'arrête.

use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use tdj_core::protocol::WindowMessage;
use tdj_platform::ipc::{BindError, Connection, Endpoint, Server};

/// Le temps laissé à la fenêtre ouverte pour répondre : au-delà, l'interface
/// ouvre la sienne.
const ANSWER_WAIT: Duration = Duration::from_secs(2);

pub enum Claim {
    /// Cette interface ouvre la fenêtre. Chaque demande d'une interface lancée
    /// après elle arrive dans `shows`. Si le socket n'a pas pu être tenu,
    /// `shows` est fermé d'emblée : la boucle qui l'écoute s'arrête aussitôt.
    Open { shows: Receiver<ShowRequest> },
    /// L'interface qui tient la fenêtre l'a montrée : celle-ci s'arrête.
    Shown,
}

/// Une demande de se montrer. [`ShowRequest::done`] répond à l'interface qui
/// l'a faite, une fois la fenêtre montrée ; sans réponse, elle ouvre la sienne.
pub struct ShowRequest {
    done: Sender<()>,
}

impl ShowRequest {
    pub fn done(self) {
        let _ = self.done.try_send(());
    }
}

/// Tient le socket de la fenêtre de l'utilisateur, ou demande à celle qui le
/// tient de se montrer.
pub fn claim() -> Claim {
    match tdj_store::data_dir() {
        Ok(dir) => claim_at(&Endpoint::for_current_user(&dir).window(), ANSWER_WAIT),
        // agent_client::run dira l'erreur.
        Err(_) => unguarded(),
    }
}

/// Faute de réponse, l'interface ouvre sa fenêtre : deux fenêtres valent mieux
/// qu'aucune.
fn claim_at(endpoint: &Endpoint, wait: Duration) -> Claim {
    match Server::bind(endpoint) {
        Ok(server) => Claim::Open {
            shows: serve(server),
        },
        Err(BindError::AlreadyRunning) => match show(endpoint, wait) {
            Ok(()) => Claim::Shown,
            Err(e) => {
                eprintln!("temps-de-jeu : la fenêtre déjà ouverte ne répond pas : {e}");
                unguarded()
            }
        },
        Err(e) => {
            eprintln!("temps-de-jeu : socket de la fenêtre : {e}");
            unguarded()
        }
    }
}

fn unguarded() -> Claim {
    Claim::Open {
        shows: async_channel::bounded(1).1,
    }
}

/// Chaque connexion a son fil : une interface qui se connecte sans rien
/// demander (la sonde de `Server::bind` sous Windows) ne retient pas les
/// suivantes.
fn serve(server: Server) -> Receiver<ShowRequest> {
    let (requests, shows) = async_channel::unbounded();
    thread::spawn(move || {
        loop {
            match server.accept() {
                Ok(connection) => {
                    let requests = requests.clone();
                    thread::spawn(move || answer(connection, &requests));
                }
                Err(e) => {
                    eprintln!("temps-de-jeu : connexion à la fenêtre refusée : {e}");
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    });
    shows
}

fn answer(mut connection: Connection, requests: &Sender<ShowRequest>) {
    let Ok(Some(WindowMessage::Show)) = connection.recv::<WindowMessage>() else {
        return;
    };
    let (done, shown) = async_channel::bounded(1);
    if requests.send_blocking(ShowRequest { done }).is_ok() && shown.recv_blocking().is_ok() {
        let _ = connection.send(&WindowMessage::Shown);
    }
}

fn show(endpoint: &Endpoint, wait: Duration) -> io::Result<()> {
    // Le premier plan passe de l'agent, qui l'a reçu du clic sur l'icône, à
    // cette interface, puis d'elle à la fenêtre ouverte.
    #[cfg(windows)]
    tdj_platform::windows::allow_any_foreground();
    let mut connection = connect_soon(endpoint)?;
    connection.send(&WindowMessage::Show)?;
    let (answered, answer) = mpsc::channel();
    thread::spawn(move || {
        let _ = answered.send(connection.recv::<WindowMessage>());
    });
    match answer.recv_timeout(wait) {
        Ok(Ok(Some(WindowMessage::Shown))) => Ok(()),
        Ok(Ok(_)) => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "fermée sans répondre",
        )),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "pas de réponse")),
    }
}

/// Sous Unix, le socket d'une interface qui vient de prendre le verrou n'est
/// pas encore lié : on lui laisse un instant.
fn connect_soon(endpoint: &Endpoint) -> io::Result<Connection> {
    let deadline = Instant::now() + Duration::from_millis(200);
    loop {
        match Connection::connect(endpoint) {
            Ok(connection) => return Ok(connection),
            Err(e) if Instant::now() >= deadline => return Err(e),
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const WAIT: Duration = Duration::from_millis(500);

    fn endpoint(dir: &tempfile::TempDir, name: &str) -> Endpoint {
        if cfg!(windows) {
            Endpoint::new(format!(
                r"\\.\pipe\tdj-test-{}-fenetre-{name}",
                std::process::id()
            ))
        } else {
            Endpoint::new(dir.path().join(format!("{name}.sock")))
        }
    }

    /// La fenêtre ouverte : elle répond à chaque demande, et les compte.
    fn holder(endpoint: &Endpoint) -> Arc<AtomicUsize> {
        let Claim::Open { shows } = claim_at(endpoint, WAIT) else {
            panic!("la première interface ouvre la fenêtre");
        };
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        thread::spawn(move || {
            while let Ok(request) = shows.recv_blocking() {
                counted.fetch_add(1, Ordering::SeqCst);
                request.done();
            }
        });
        count
    }

    #[test]
    fn a_later_claim_shows_the_first_window() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "suivante");
        let shown = holder(&endpoint);
        assert!(matches!(claim_at(&endpoint, WAIT), Claim::Shown));
        assert!(matches!(claim_at(&endpoint, WAIT), Claim::Shown));
        assert_eq!(shown.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_silent_connection_neither_shows_nor_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "muette");
        let shown = holder(&endpoint);
        drop(Connection::connect(&endpoint).unwrap());
        let _silent = Connection::connect(&endpoint).unwrap();
        assert!(matches!(claim_at(&endpoint, WAIT), Claim::Shown));
        assert_eq!(shown.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn without_an_answer_the_later_claim_opens_its_own_window() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "sans-reponse");
        let Claim::Open { shows: _kept } = claim_at(&endpoint, WAIT) else {
            panic!("la première interface ouvre la fenêtre");
        };
        assert!(matches!(claim_at(&endpoint, WAIT), Claim::Open { .. }));
    }
}
