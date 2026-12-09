//! Ce qui réveille la boucle de l'agent entre deux sondages : les commandes
//! de l'interface et le « Quitter » de l'icône. Les fils du socket et de
//! l'icône les déposent avec une [`Doorbell`] ; la boucle les prend dans son
//! [`Inbox`], sur son fil.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use crate::ipc::Command;

#[derive(Debug)]
pub enum Input {
    /// Une commande de l'interface, avec la connexion où répondre.
    Command(Command),
    /// « Quitter et arrêter le suivi », depuis le menu de l'icône.
    Quit,
    /// Clic principal sur l'icône, à cet endroit : le popover (T049).
    #[cfg(any(windows, target_os = "macos"))]
    TrayClick(tray_icon::Rect),
}

/// Dépose une entrée et réveille la boucle. Sous Windows et macOS, la boucle
/// attend dans celle de `tao`, que seul un événement réveille ; ailleurs elle
/// attend sur la file elle-même et la sonnette ne fait rien.
#[derive(Clone)]
pub struct Doorbell {
    queue: Sender<Input>,
    ring: Arc<dyn Fn() + Send + Sync>,
}

impl Doorbell {
    /// `false` quand la boucle s'est arrêtée.
    pub fn post(&self, input: Input) -> bool {
        let posted = self.queue.send(input).is_ok();
        if posted {
            (self.ring)();
        }
        posted
    }
}

pub struct Inbox(Receiver<Input>);

impl Inbox {
    /// Attend la prochaine entrée, au plus `timeout`.
    #[cfg(any(test, not(any(windows, target_os = "macos"))))]
    pub fn wait(&self, timeout: std::time::Duration) -> Option<Input> {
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
    pub fn take(&self) -> Option<Input> {
        self.0.try_recv().ok()
    }
}

pub fn channel(ring: impl Fn() + Send + Sync + 'static) -> (Doorbell, Inbox) {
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
