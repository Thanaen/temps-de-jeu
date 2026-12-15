//! Réponses aux commandes de l'interface (contracts/ipc.md) qui ne touchent
//! pas au suivi : `quit` et `set_setting`. Les corrections des programmes et
//! des jeux sont à l'agent (`Agent::correct`) ; les autres arrivent avec les
//! lots qui les écrivent en base.

use tdj_core::protocol::{AgentMessage, CommandResult, ErrorCode, Outcome, Setting, UiMessage};
use tdj_store::Store;

use crate::report;

/// La réponse à `message`, après l'avoir appliqué à `store`. `hello` n'en
/// appelle pas, ni les corrections que sert `Agent::correct`.
pub fn answer(message: &UiMessage, store: &Store) -> Option<AgentMessage> {
    if message.is_correction() {
        return None;
    }
    let request_id = message.request_id()?;
    let outcome = match message {
        UiMessage::Quit { .. } => Outcome::Done { undo: None },
        UiMessage::SetSetting { key, value, .. } => set(store, key, value),
        // `wipe_all` est servi par la boucle (lib.rs), qui vide aussi les
        // jaquettes ; `refresh_metadata` arrive avec son lot.
        _ => Outcome::Failed(ErrorCode::Internal),
    };
    Some(AgentMessage::Result(CommandResult {
        request_id,
        outcome,
    }))
}

/// Non annulable (contracts/ipc.md) : la bascule se défait d'un autre clic.
fn set(store: &Store, key: &str, value: &str) -> Outcome {
    let Some(setting) = Setting::parse(key, value) else {
        return Outcome::Failed(ErrorCode::Invalid);
    };
    let written = match setting {
        Setting::InternetAccess(on) => store.set_internet_access(on),
    };
    match written {
        Ok(()) => Outcome::Done { undo: None },
        Err(e) => {
            report(format!("réglage {key} : {e}"));
            Outcome::Failed(ErrorCode::Internal)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(message: &UiMessage, store: &Store) -> Outcome {
        match answer(message, store) {
            Some(AgentMessage::Result(result)) => result.outcome,
            other => panic!("réponse attendue, reçu {other:?}"),
        }
    }

    #[test]
    fn set_setting_writes_internet_access_both_ways() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let done = Outcome::Done { undo: None };
        let off = Setting::InternetAccess(false).message(1);
        assert_eq!(outcome(&off, &store), done);
        assert!(!store.internet_access().unwrap());
        let on = Setting::InternetAccess(true).message(2);
        assert_eq!(outcome(&on, &store), done);
        assert!(store.internet_access().unwrap());
    }

    #[test]
    fn an_unknown_setting_is_refused_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        for (key, value) in [("internet_access", "non"), ("theme", "0")] {
            let message = UiMessage::SetSetting {
                request_id: 3,
                key: key.into(),
                value: value.into(),
            };
            assert_eq!(
                outcome(&message, &store),
                Outcome::Failed(ErrorCode::Invalid)
            );
        }
        assert!(store.internet_access().unwrap());
    }

    #[test]
    fn the_answer_carries_the_request_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        assert_eq!(
            answer(&UiMessage::Quit { request_id: 9 }, &store),
            Some(AgentMessage::Result(CommandResult {
                request_id: 9,
                outcome: Outcome::Done { undo: None },
            }))
        );
    }
}
