//! Corrections demandées par l'interface (T063, contracts/ipc.md) :
//! `mark_not_game`, `mark_game`, `restore_dismissed` et `undo`.
//!
//! La base fait l'écriture (`tdj_store::corrections`). L'agent garde les
//! jetons d'annulation jusqu'à leur échéance, purge alors (FR-020), et
//! oublie ce qu'il avait conclu des programmes touchés : le sondage suivant
//! les réexamine, ouvre ou clôt leurs sessions.

use std::collections::BTreeMap;

use tdj_core::clock::Clock;
use tdj_core::platform::{ActivitySource, Autostart, ForegroundSource, PowerEvents, ProcessSource};
use tdj_core::protocol::{CommandResult, ErrorCode, Outcome, UiMessage, Undo};
use tdj_store::{Dismissal, Refused};

use super::Agent;
use crate::report;

/// Écarts encore annulables, par jeton.
#[derive(Default)]
pub(super) struct Undos {
    next: u64,
    pending: BTreeMap<String, Dismissal>,
}

impl Undos {
    fn add(&mut self, dismissal: Dismissal) -> Undo {
        self.next += 1;
        let undo = Undo {
            token: format!("u-{}", self.next),
            until: dismissal.until,
        };
        self.pending.insert(undo.token.clone(), dismissal);
        undo
    }

    /// L'écart du jeton, s'il est encore annulable à `now_ms`.
    fn take(&mut self, token: &str, now_ms: i64) -> Option<Dismissal> {
        self.pending
            .remove(token)
            .filter(|dismissal| now_ms < dismissal.until)
    }

    /// Oublie les jetons échus ; vrai s'il y en avait : la purge est due.
    pub(super) fn expire(&mut self, now_ms: i64) -> bool {
        let before = self.pending.len();
        self.pending.retain(|_, dismissal| now_ms < dismissal.until);
        self.pending.len() != before
    }

    /// Prochaine échéance : le sondage ne la dépasse pas.
    pub(super) fn next_deadline(&self) -> Option<i64> {
        self.pending.values().map(|dismissal| dismissal.until).min()
    }
}

/// Une correction appliquée : les identités dont la décision est à revoir,
/// et le jeton d'annulation s'il y en a un.
type Applied = (Vec<String>, Option<Undo>);

impl<C, P, F, A, W, S> Agent<C, P, F, A, W, S>
where
    C: Clock,
    P: ProcessSource,
    F: ForegroundSource,
    A: ActivitySource,
    W: PowerEvents,
    S: Autostart,
{
    /// Applique une correction de l'interface ; `None` si `message` n'en est
    /// pas une. Après une écriture, ce que `live` lit est relu ; les sessions
    /// suivent au sondage suivant.
    pub fn correct(&mut self, message: &UiMessage) -> Option<CommandResult> {
        let now = self.probe.clock.now().0;
        let (request_id, applied) = match message {
            UiMessage::MarkNotGame { request_id, target } => (
                *request_id,
                self.store.dismiss(*target, now).map(|done| {
                    done.map(|dismissal| {
                        let identities = identities(&dismissal);
                        (identities, Some(self.undos.add(dismissal)))
                    })
                }),
            ),
            UiMessage::MarkGame {
                request_id,
                program_id,
                game_id,
            } => (
                *request_id,
                self.store
                    .mark_game(*program_id, *game_id, now)
                    .map(|done| done.map(|(identity, _)| (vec![identity], None))),
            ),
            UiMessage::RestoreDismissed {
                request_id,
                program_id,
            } => (
                *request_id,
                self.store
                    .restore_dismissed(*program_id)
                    .map(|done| done.map(|identity| (vec![identity], None))),
            ),
            UiMessage::Undo {
                request_id,
                undo_token,
            } => (*request_id, self.undo(undo_token, now)),
            _ => return None,
        };
        let outcome = match applied {
            Ok(Ok((identities, undo))) => {
                for identity in &identities {
                    self.recognizer.forget(identity);
                }
                self.refresh(true, self.probe.clock.now());
                Outcome::Done { undo }
            }
            Ok(Err(Refused::NotFound)) => Outcome::Failed(ErrorCode::NotFound),
            Ok(Err(Refused::Invalid)) => Outcome::Failed(ErrorCode::Invalid),
            Err(e) => {
                report(e);
                Outcome::Failed(ErrorCode::Internal)
            }
        };
        Some(CommandResult {
            request_id,
            outcome,
        })
    }

    /// Un jeton échu, inconnu ou déjà servi est refusé (`invalid`).
    fn undo(&mut self, token: &str, now: i64) -> tdj_store::Result<Result<Applied, Refused>> {
        let Some(dismissal) = self.undos.take(token, now) else {
            return Ok(Err(Refused::Invalid));
        };
        let restored = self.store.undo_dismissal(&dismissal)?;
        Ok(if restored {
            Ok((identities(&dismissal), None))
        } else {
            Err(Refused::Invalid)
        })
    }

    /// Purge échue d'un écart que personne n'a annulé (FR-020).
    pub(super) fn purge_due(&mut self, now: i64) {
        if self.undos.expire(now)
            && let Err(e) = self.store.purge_expired(now)
        {
            report(e);
        }
    }
}

fn identities(dismissal: &Dismissal) -> Vec<String> {
    dismissal
        .programs
        .iter()
        .map(|program| program.identity.clone())
        .collect()
}

#[cfg(test)]
mod tests;
