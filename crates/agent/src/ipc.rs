//! Côté agent du socket local (T015, T037, contracts/ipc.md).
//!
//! Chaque connexion a un fil qui lit et un fil qui écrit : la boucle de suivi
//! ne touche jamais un socket. Elle publie l'état en direct dans un
//! [`Service`], qui le met dans la file d'écriture de chaque interface
//! connectée ; les commandes reçues lui arrivent par sa sonnette
//! ([`Doorbell`]).
//!
//! Ces files ne sont pas bornées : une interface figée rattrape son retard
//! quand elle relit (un `live` toutes les 10 secondes, quelques Ko par
//! heure). Une connexion n'est retirée que quand son fil d'écriture n'arrive
//! plus à écrire (l'autre bout a disparu) ou que son fil de lecture finit.

use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use tdj_core::protocol::{
    AgentMessage, CommandResult, ErrorCode, Hello, Live, Outcome, PROTOCOL_VERSION, UiMessage,
};
use tdj_platform::ipc::{Connection, Server};

use crate::inbox::{Doorbell, Input};
use crate::report;

/// Pendant une session, `live` repart au moins à cette cadence (contracts/ipc.md).
const LIVE_EVERY: Duration = Duration::from_secs(10);
/// Temps laissé aux réponses en attente pour partir avant l'arrêt.
const FLUSH: Duration = Duration::from_secs(1);

pub type ConnectionId = u64;

/// Une commande de l'interface, avec la connexion où répondre.
#[derive(Debug)]
pub struct Command {
    pub from: ConnectionId,
    pub message: UiMessage,
}

impl Command {
    pub fn is_quit(&self) -> bool {
        matches!(self.message, UiMessage::Quit { .. })
    }

    /// Réponse à la commande. Seul `quit` est servi pour l'instant ; les
    /// corrections arrivent avec les lots qui les écrivent en base.
    pub fn answer(&self) -> Option<AgentMessage> {
        let not_yet = Outcome::Failed(ErrorCode::Internal);
        let (request_id, outcome) = match self.message {
            UiMessage::Hello(_) => return None,
            UiMessage::Quit { request_id } => (request_id, Outcome::Done { undo: None }),
            UiMessage::MarkNotGame { request_id, .. }
            | UiMessage::MarkGame { request_id, .. }
            | UiMessage::RenameGame { request_id, .. }
            | UiMessage::MergeGames { request_id, .. }
            | UiMessage::SplitGame { request_id, .. }
            | UiMessage::DeleteSession { request_id, .. }
            | UiMessage::DeleteGame { request_id, .. }
            | UiMessage::Undo { request_id, .. }
            | UiMessage::RestoreDismissed { request_id, .. }
            | UiMessage::WipeAll { request_id, .. }
            | UiMessage::SetSetting { request_id, .. }
            | UiMessage::RefreshMetadata { request_id, .. } => (request_id, not_yet),
        };
        Some(AgentMessage::Result(CommandResult {
            request_id,
            outcome,
        }))
    }
}

#[derive(Default)]
struct Hub {
    /// Dernier état publié, donné tout de suite à une nouvelle connexion.
    live: Option<Live>,
    connections: BTreeMap<ConnectionId, Sender<AgentMessage>>,
    next_id: ConnectionId,
    /// Fils d'écriture lancés.
    writers: usize,
}

impl Hub {
    /// Met `message` dans la file de chaque connexion. Une connexion dont le
    /// fil d'écriture a fini est retirée.
    fn broadcast(&mut self, message: &AgentMessage) {
        self.connections
            .retain(|_, queue| queue.send(message.clone()).is_ok());
    }
}

/// Ce que la boucle de suivi tient du socket.
pub struct Service {
    hub: Arc<Mutex<Hub>>,
    writers_done: Receiver<()>,
    /// Dernier `live` envoyé, et quand.
    last_sent: Option<(Live, Instant)>,
}

impl Service {
    /// Accepte les connexions de l'interface, chacune sur ses fils, et
    /// dépose leurs commandes avec `doorbell`.
    pub fn start(server: Arc<Server>, app_version: &'static str, doorbell: Doorbell) -> Service {
        let hub = Arc::new(Mutex::new(Hub::default()));
        let (done_tx, writers_done) = mpsc::channel();
        let accepting = Arc::clone(&hub);
        thread::spawn(move || {
            loop {
                match server.accept() {
                    Ok(conn) => {
                        let (hub, commands, done) =
                            (Arc::clone(&accepting), doorbell.clone(), done_tx.clone());
                        thread::spawn(move || serve(conn, app_version, hub, &commands, &done));
                    }
                    Err(e) => report(format!("connexion refusée : {e}")),
                }
            }
        });
        Service {
            hub,
            writers_done,
            last_sent: None,
        }
    }

    /// Publie l'état après un sondage : `live` part quand il a changé, ou
    /// toutes les 10 secondes pendant une session ; `data_changed` après une
    /// écriture.
    pub fn publish(&mut self, live: Live, wrote: bool, now: Instant) {
        let mut hub = lock(&self.hub);
        let changed = self
            .last_sent
            .as_ref()
            .is_none_or(|(last, _)| shape(last) != shape(&live));
        let due = live.current.is_some()
            && self
                .last_sent
                .as_ref()
                .is_none_or(|(_, at)| now.duration_since(*at) >= LIVE_EVERY);
        hub.live = Some(live.clone());
        if changed || due {
            hub.broadcast(&AgentMessage::Live(live.clone()));
            self.last_sent = Some((live, now));
        }
        if wrote {
            hub.broadcast(&AgentMessage::DataChanged);
        }
    }

    /// Répond sur la connexion d'où vient une commande, si elle vit encore.
    pub fn reply(&self, to: ConnectionId, message: AgentMessage) {
        let mut hub = lock(&self.hub);
        if let Some(queue) = hub.connections.get(&to)
            && queue.send(message).is_err()
        {
            hub.connections.remove(&to);
        }
    }

    /// Avant l'arrêt : laisse partir les messages en attente, sans attendre
    /// plus d'une seconde une interface qui ne lit plus.
    pub fn close(&self) {
        let writers = {
            let mut hub = lock(&self.hub);
            // Sans file à leur bout, les fils d'écriture s'arrêtent une fois
            // vidées leurs files.
            hub.connections.clear();
            hub.writers
        };
        let deadline = Instant::now() + FLUSH;
        for _ in 0..writers {
            let left = deadline.saturating_duration_since(Instant::now());
            if self.writers_done.recv_timeout(left).is_err() {
                break;
            }
        }
    }
}

fn lock(hub: &Mutex<Hub>) -> MutexGuard<'_, Hub> {
    hub.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// L'état tel que l'interface le voit changer : le temps qui passe n'est pas
/// un changement. Pendant une session, ni l'heure ni les minutes jouées n'en
/// sont, l'interface les interpole.
fn shape(live: &Live) -> Live {
    let mut shape = live.clone();
    shape.now = 0;
    if let Some(current) = &mut shape.current {
        current.active_ms = 0;
        shape.today_active_ms = 0;
    }
    shape
}

/// Sert une connexion : échange initial, puis lecture des commandes ; un fil
/// à part écrit tout ce qui lui est destiné.
fn serve(
    mut conn: Connection,
    app_version: &str,
    hub: Arc<Mutex<Hub>>,
    doorbell: &Doorbell,
    done: &Sender<()>,
) {
    let theirs = match conn.hello::<UiMessage>(&Hello::current(app_version)) {
        Ok(hello) => hello,
        Err(e) => {
            report(format!("échange initial raté : {e}"));
            return;
        }
    };
    if theirs.protocol != PROTOCOL_VERSION {
        // L'interface affichera qu'il faut redémarrer l'app ; l'agent continue
        // de suivre et ne comprend d'elle que `quit`, dont la forme ne change
        // pas d'une version à l'autre (contracts/ipc.md).
        report(format!(
            "interface {} au protocole {}, agent au protocole {PROTOCOL_VERSION}",
            theirs.app_version, theirs.protocol
        ));
        if let Ok(Some(message @ UiMessage::Quit { .. })) = conn.recv::<UiMessage>() {
            // Sans inscription : la réponse ne part pas, la fermeture du
            // socket en tient lieu.
            let from = {
                let mut hub = lock(&hub);
                hub.next_id += 1;
                hub.next_id - 1
            };
            doorbell.post(Input::Command(Command { from, message }));
        }
        return;
    }
    let (mut inbox, mut outbox) = conn.split();
    let (queue, outgoing) = mpsc::channel::<AgentMessage>();
    let id = {
        let mut hub = lock(&hub);
        // L'état courant d'abord, puis la connexion s'inscrit : sous le même
        // verrou, aucune publication ne passe entre les deux.
        if let Some(live) = &hub.live {
            let _ = queue.send(AgentMessage::Live(live.clone()));
        }
        let id = hub.next_id;
        hub.next_id += 1;
        hub.connections.insert(id, queue);
        hub.writers += 1;
        id
    };
    let (writer_hub, done) = (Arc::clone(&hub), done.clone());
    thread::spawn(move || {
        for message in outgoing {
            if outbox.send(&message).is_err() {
                // L'autre bout a disparu : plus rien à lui écrire.
                lock(&writer_hub).connections.remove(&id);
                break;
            }
        }
        let _ = done.send(());
    });

    loop {
        match inbox.recv::<UiMessage>() {
            Ok(Some(message)) => {
                if !doorbell.post(Input::Command(Command { from: id, message })) {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                report(format!("message illisible : {e}"));
                break;
            }
        }
    }
    lock(&hub).connections.remove(&id);
}

#[cfg(test)]
mod tests;
