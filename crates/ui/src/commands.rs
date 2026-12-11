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

/// Envoie une commande et rend la réponse de l'agent.
pub type Ask = Arc<dyn Fn(UiMessage) -> Result<Outcome, String> + Send + Sync>;

pub struct Commands(Ask);

impl Global for Commands {}

impl Commands {
    #[cfg(test)]
    pub fn new(ask: Ask) -> Commands {
        Commands(ask)
    }

    /// L'agent de l'utilisateur, sur le socket de son dossier de données.
    pub fn agent(app_version: &'static str) -> Commands {
        Commands(Arc::new(move |message| {
            let dir = tdj_store::data_dir().map_err(|e| e.to_string())?;
            let endpoint = Endpoint::for_current_user(&dir);
            agent_client::ask(&endpoint, app_version, message, WAIT).map_err(|e| e.to_string())
        }))
    }

    /// La commande part en arrière-plan ; la tâche rend la réponse.
    pub fn send(&self, message: UiMessage, cx: &App) -> Task<Result<Outcome, String>> {
        let ask = Arc::clone(&self.0);
        cx.background_spawn(async move { ask(message) })
    }
}
