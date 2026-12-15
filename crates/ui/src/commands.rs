//! Les commandes de l'interface à l'agent (contracts/ipc.md), en global GPUI.
//! Chacune part sur sa propre connexion, hors du fil de l'interface : la
//! liaison de l'état en direct ne fait que lire.

use std::sync::Arc;
use std::time::Duration;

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
    #[cfg(test)]
    latency: Option<Latency>,
}

impl Global for Commands {}

impl Commands {
    #[cfg(test)]
    pub fn new(ask: Ask) -> Commands {
        Commands { ask, latency: None }
    }

    /// Une réponse revient après `latency`, sur l'horloge des tests.
    #[cfg(test)]
    pub fn with_latency(ask: Ask, latency: Latency) -> Commands {
        Commands {
            ask,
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
            #[cfg(test)]
            latency: None,
        }
    }

    /// La commande part en arrière-plan ; la tâche rend la réponse.
    pub fn send(&self, message: UiMessage, cx: &App) -> Task<Result<Outcome, String>> {
        let ask = Arc::clone(&self.ask);
        #[cfg(test)]
        if let Some(latency) = &self.latency {
            let late = cx.background_executor().timer(latency(&message));
            return cx.background_spawn(async move {
                late.await;
                ask(message)
            });
        }
        cx.background_spawn(async move { ask(message) })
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
