//! Les commandes de l'interface à l'agent (contracts/ipc.md), en global GPUI.
//! Chacune part sur sa propre connexion, hors du fil de l'interface : la
//! liaison de l'état en direct ne fait que lire. Elles partent l'une après
//! l'autre, dans l'ordre où l'interface les envoie : l'agent sert chaque
//! connexion sur son fil, et deux bascules rapides pourraient sinon arriver
//! dans le désordre.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::Receiver;
use gpui::{App, AppContext as _, Global, Task};
use tdj_core::protocol::{Outcome, UiMessage};
use tdj_platform::ipc::Endpoint;

use crate::agent_client;

/// Temps laissé à l'agent pour répondre : il sert les commandes entre deux
/// sondages.
const WAIT: Duration = Duration::from_secs(2);
/// « Tout effacer » récrit la base entière : une réponse tardive dirait
/// « rien n'a été effacé » d'un effacement fait.
const WIPE_WAIT: Duration = Duration::from_secs(30);

/// Envoie une commande et rend la réponse de l'agent.
pub type Ask = Arc<dyn Fn(UiMessage) -> Result<Outcome, String> + Send + Sync>;

/// Le temps que met une réponse à revenir, par commande : les tests y
/// font attendre une réponse sur l'horloge simulée.
#[cfg(test)]
pub type Latency = Arc<dyn Fn(&UiMessage) -> Duration + Send + Sync>;

pub struct Commands {
    ask: Ask,
    /// Se ferme quand la dernière commande envoyée a sa réponse, ou l'a
    /// attendue en vain : la suivante attend ce moment pour partir.
    previous: Mutex<Option<Receiver<()>>>,
    #[cfg(test)]
    latency: Option<Latency>,
}

impl Global for Commands {}

impl Commands {
    #[cfg(test)]
    pub fn new(ask: Ask) -> Commands {
        Commands {
            ask,
            previous: Mutex::default(),
            latency: None,
        }
    }

    /// Une réponse revient après `latency`, sur l'horloge des tests.
    #[cfg(test)]
    pub fn with_latency(ask: Ask, latency: Latency) -> Commands {
        Commands {
            ask,
            previous: Mutex::default(),
            latency: Some(latency),
        }
    }

    /// L'agent de l'utilisateur, sur le socket de son dossier de données.
    pub fn agent(app_version: &'static str) -> Commands {
        Commands {
            ask: Arc::new(move |message| {
                let dir = tdj_store::data_dir().map_err(|e| e.to_string())?;
                let endpoint = Endpoint::for_current_user(&dir);
                let wait = match message {
                    UiMessage::WipeAll { .. } => WIPE_WAIT,
                    _ => WAIT,
                };
                agent_client::ask(&endpoint, app_version, message, wait).map_err(|e| e.to_string())
            }),
            previous: Mutex::default(),
            #[cfg(test)]
            latency: None,
        }
    }

    /// La commande part en arrière-plan, après celles envoyées avant elle ;
    /// la tâche rend la réponse.
    pub fn send(&self, message: UiMessage, cx: &App) -> Task<Result<Outcome, String>> {
        let ask = Arc::clone(&self.ask);
        // `_answered` tombe avec la tâche, finie ou abandonnée.
        let (_answered, done) = async_channel::bounded::<()>(1);
        let previous = self
            .previous
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replace(done);
        #[cfg(test)]
        let late = self
            .latency
            .as_ref()
            .map(|latency| (cx.background_executor().clone(), latency(&message)));
        cx.background_spawn(async move {
            let _answered = _answered;
            if let Some(previous) = previous {
                let _ = previous.recv().await;
            }
            #[cfg(test)]
            if let Some((executor, latency)) = late {
                executor.timer(latency).await;
            }
            ask(message)
        })
    }
}

/// Écrit dans le journal une demande refusée par l'agent ou restée sans
/// réponse ; une demande faite ne dit rien.
pub fn log(what: &str, outcome: &Result<Outcome, String>) {
    match outcome {
        Ok(Outcome::Done { .. }) => {}
        Ok(Outcome::Failed(code)) => {
            // Sans accord : `what` est tantôt féminin (« fusion »), tantôt
            // masculin (« renommage »).
            eprintln!("temps-de-jeu : {what} : refus de l'agent ({code:?})");
        }
        Err(e) => eprintln!("temps-de-jeu : {what} : {e}"),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use gpui::TestAppContext;
    use tdj_core::protocol::Setting;

    use super::*;

    /// L'agent reçoit les commandes dans l'ordre où elles sont parties,
    /// même quand la première tarde à lui parvenir.
    #[gpui::test]
    async fn commands_reach_the_agent_in_order(cx: &mut TestAppContext) {
        let received = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&received);
        let commands = Commands::with_latency(
            Arc::new(move |message| {
                log.lock().unwrap().push(message.request_id());
                Ok(Outcome::Done { undo: None })
            }),
            Arc::new(|message| match message.request_id() {
                Some(1) => Duration::from_millis(300),
                _ => Duration::ZERO,
            }),
        );
        let (off, on) = cx.update(|cx| {
            (
                commands.send(Setting::InternetAccess(false).message(1), cx),
                commands.send(Setting::InternetAccess(true).message(2), cx),
            )
        });
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(off.await.is_ok() && on.await.is_ok());
        assert_eq!(*received.lock().unwrap(), [Some(1), Some(2)]);
    }
}
