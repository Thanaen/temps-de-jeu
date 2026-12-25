//! Ce qui réveille la boucle de l'agent entre deux sondages : les commandes
//! de l'interface, le « Quitter » de l'icône et les jaquettes arrivées. Les
//! fils du socket, de l'icône et des jaquettes les déposent avec une
//! [`Doorbell`] ; la boucle les prend dans son [`Inbox`], sur son fil.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use crate::ipc::Command;

#[derive(Debug)]
pub enum Input {
    /// Une commande de l'interface, avec la connexion où répondre.
    Command(Command),
    /// Une jaquette est arrivée, ou une autre peut être demandée.
    Covers,
    /// « Quitter et arrêter le suivi », depuis le menu de l'icône.
    Quit,
}

/// Dépose une entrée et réveille la boucle. Sous Windows et macOS, la boucle
/// attend dans celle de `tao`, que seul un événement réveille ; ailleurs elle
/// attend sur la file elle-même et la sonnette ne fait rien.
/// Le popover a sa propre file (`Doorbell<popover::Event>`), qui réveille la
/// même boucle.
pub struct Doorbell<T = Input> {
    queue: Sender<T>,
    ring: Arc<dyn Fn() + Send + Sync>,
}

impl<T> Clone for Doorbell<T> {
    fn clone(&self) -> Self {
        Doorbell {
            queue: self.queue.clone(),
            ring: Arc::clone(&self.ring),
        }
    }
}

impl<T> Doorbell<T> {
    /// `false` quand la boucle s'est arrêtée.
    pub fn post(&self, input: T) -> bool {
        let posted = self.queue.send(input).is_ok();
        if posted {
            (self.ring)();
        }
        posted
    }
}

pub struct Inbox<T = Input>(Receiver<T>);

impl<T> Inbox<T> {
    /// Attend la prochaine entrée, au plus `timeout`.
    #[cfg(any(test, not(any(windows, target_os = "macos"))))]
    pub fn wait(&self, timeout: std::time::Duration) -> Option<T> {
        use std::sync::mpsc::RecvTimeoutError;

        match self.0.recv_timeout(timeout) {
            Ok(input) => Some(input),
            Err(RecvTimeoutError::Timeout) => None,
            // Plus personne ne dépose : le suivi continue, au rythme du sondage.
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(timeout);
                None
            }
        }
    }

    /// L'entrée suivante si elle est déjà là.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn take(&self) -> Option<T> {
        self.0.try_recv().ok()
    }
}

pub fn channel<T>(ring: impl Fn() + Send + Sync + 'static) -> (Doorbell<T>, Inbox<T>) {
    let (queue, inbox) = mpsc::channel();
    (
        Doorbell {
            queue,
            ring: Arc::new(ring),
        },
        Inbox(inbox),
    )
}

#[cfg(test)]
mod tests;
