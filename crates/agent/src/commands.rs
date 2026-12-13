//! Réponses aux commandes de l'interface (contracts/ipc.md) qui ne touchent
//! pas au suivi : `quit` et `set_setting`. Les corrections des programmes
//! sont à l'agent (`Agent::correct`) ; les autres arrivent avec les lots qui
//! les écrivent en base.

use tdj_core::protocol::{AgentMessage, CommandResult, ErrorCode, Outcome, Setting, UiMessage};
use tdj_store::Store;

use crate::report;

/// La réponse à `message`, après l'avoir appliqué à `store`. `hello` n'en
/// appelle pas, ni les corrections que sert `Agent::correct`.
pub fn answer(message: &UiMessage, store: &Store) -> Option<AgentMessage> {
    let not_yet = Outcome::Failed(ErrorCode::Internal);
    let (request_id, outcome) = match message {
        UiMessage::Hello(_)
        | UiMessage::MarkNotGame { .. }
        | UiMessage::MarkGame { .. }
        | UiMessage::Undo { .. }
        | UiMessage::RestoreDismissed { .. } => return None,
        UiMessage::Quit { request_id } => (*request_id, Outcome::Done { undo: None }),
        UiMessage::SetSetting {
            request_id,
            key,
            value,
        } => (*request_id, set(store, key, value)),
        UiMessage::RenameGame { request_id, .. }
        | UiMessage::MergeGames { request_id, .. }
        | UiMessage::SplitGame { request_id, .. }
        | UiMessage::DeleteSession { request_id, .. }
        | UiMessage::DeleteGame { request_id, .. }
        | UiMessage::WipeAll { request_id, .. }
        | UiMessage::RefreshMetadata { request_id, .. } => (*request_id, not_yet),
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
