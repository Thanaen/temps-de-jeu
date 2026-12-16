//! Une seule fenêtre principale par utilisateur (contracts/ipc.md, « Fenêtre
//! principale »). La première interface tient le socket de la fenêtre ; une
//! interface lancée ensuite (menu de l'icône, popover, Dock, raccourci) lui
//! demande de se montrer, puis s'arrête.

use std::io;
use std::thread;

use async_channel::Receiver;
use tdj_core::protocol::WindowMessage;
use tdj_platform::ipc::{BindError, Connection, Endpoint, Server};

pub enum Claim {
    /// Cette interface ouvre la fenêtre. `shows` reçoit chaque demande d'une
    /// interface lancée après elle ; il reste muet si le socket n'a pas pu
    /// être tenu.
    Open { shows: Receiver<()> },
    /// L'interface qui tient la fenêtre a reçu la demande : celle-ci s'arrête.
    Shown,
}

/// Tient le socket de la fenêtre, ou demande à celle qui le tient de se
/// montrer. Faute de mieux, l'interface ouvre sa fenêtre : deux fenêtres
/// valent mieux qu'aucune.
pub fn claim(endpoint: &Endpoint) -> Claim {
    match Server::bind(endpoint) {
        Ok(server) => Claim::Open {
            shows: serve(server),
        },
        Err(BindError::AlreadyRunning) => match show(endpoint) {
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

/// Une connexion qui ne demande rien (la sonde de `Server::bind` sous
/// Windows) n'est pas une demande.
fn serve(server: Server) -> Receiver<()> {
    let (requests, shows) = async_channel::unbounded();
    thread::spawn(move || {
        loop {
            match server.accept() {
                Ok(mut connection) => {
                    if let Ok(Some(WindowMessage::Show)) = connection.recv::<WindowMessage>()
                        && requests.send_blocking(()).is_err()
                    {
                        return;
                    }
                }
                Err(e) => eprintln!("temps-de-jeu : connexion à la fenêtre refusée : {e}"),
            }
        }
    });
    shows
}

fn show(endpoint: &Endpoint) -> io::Result<()> {
    // Le premier plan revient à qui l'a : l'agent le passe à l'interface qu'il
    // lance au clic sur l'icône, et celle-ci le passe à la fenêtre ouverte.
    #[cfg(windows)]
    tdj_platform::windows::allow_foreground(ASFW_ANY);
    Connection::connect(endpoint)?.send(&WindowMessage::Show)
}

#[cfg(windows)]
const ASFW_ANY: u32 = u32::MAX;

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn endpoint(dir: &tempfile::TempDir) -> Endpoint {
        if cfg!(windows) {
            Endpoint::new(format!(r"\\.\pipe\tdj-test-{}-fenetre", std::process::id()))
        } else {
            Endpoint::new(dir.path().join("fenetre.sock"))
        }
    }

    fn next(shows: &Receiver<()>) -> Option<()> {
        let (done, got) = std::sync::mpsc::channel();
        let shows = shows.clone();
        thread::spawn(move || {
            let _ = done.send(shows.recv_blocking().ok());
        });
        got.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    #[test]
    fn a_second_interface_shows_the_first_one_and_stops() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir);
        let Claim::Open { shows } = claim(&endpoint) else {
            panic!("la première interface ouvre la fenêtre");
        };
        assert!(matches!(claim(&endpoint), Claim::Shown));
        assert_eq!(next(&shows), Some(()));
        assert!(matches!(claim(&endpoint), Claim::Shown));
        assert_eq!(next(&shows), Some(()));
    }

    #[test]
    fn a_connection_without_request_shows_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir);
        let Claim::Open { shows } = claim(&endpoint) else {
            panic!("la première interface ouvre la fenêtre");
        };
        drop(Connection::connect(&endpoint).unwrap());
        assert!(matches!(claim(&endpoint), Claim::Shown));
        assert_eq!(next(&shows), Some(()));
        assert!(shows.is_empty());
    }
}
