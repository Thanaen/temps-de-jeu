//! Corrections demandées par l'interface (T063, contracts/ipc.md) :
//! `mark_not_game`, `mark_game`, `restore_dismissed` et `undo`.
//!
//! La base fait l'écriture (`tdj_store::corrections`). L'agent garde les
//! jetons d'annulation, purge à l'échéance que la base retient (FR-020), et
//! oublie ce qu'il avait conclu des programmes touchés : le sondage suivant
//! les réexamine, ouvre ou clôt leurs sessions.

use std::collections::BTreeMap;

use tdj_core::clock::Clock;
use tdj_core::platform::{ActivitySource, Autostart, ForegroundSource, PowerEvents, ProcessSource};
use tdj_core::protocol::{CommandResult, ErrorCode, Outcome, UiMessage, Undo};
use tdj_store::{Dismissal, Error, Refused};

use super::Agent;
use crate::report;

const PURGE_RETRY_MS: i64 = 60_000;

/// Écarts encore annulables, par jeton.
pub(super) struct Undos {
    /// Début de l'agent : un jeton d'un agent d'avant ne vaut rien ici.
    epoch: i64,
    next: u64,
    pending: BTreeMap<String, Dismissal>,
}

impl Undos {
    pub(super) fn new(epoch: i64) -> Undos {
        Undos {
            epoch,
            next: 0,
            pending: BTreeMap::new(),
        }
    }

    fn add(&mut self, dismissal: Dismissal, now_ms: i64) -> Undo {
        self.pending.retain(|_, dismissal| now_ms < dismissal.until);
        self.next += 1;
        let undo = Undo {
            token: format!("u-{}-{}", self.epoch, self.next),
            until: dismissal.until,
        };
        self.pending.insert(undo.token.clone(), dismissal);
        undo
    }

    /// L'écart du jeton, s'il est encore annulable à `now_ms`.
    fn get(&self, token: &str, now_ms: i64) -> Option<&Dismissal> {
        self.pending
            .get(token)
            .filter(|dismissal| now_ms < dismissal.until)
    }
}

/// Une correction appliquée.
struct Applied {
    /// Identités dont la décision est à revoir.
    forget: Vec<String>,
    undo: Option<Undo>,
}

impl Applied {
    fn forget(identity: String) -> Applied {
        Applied {
            forget: vec![identity],
            undo: None,
        }
    }
}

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
    /// pas une. Le sondage suivant en tire les sessions et l'état en direct.
    pub fn correct(&mut self, message: &UiMessage) -> Option<CommandResult> {
        let now = self.probe.clock.now().0;
        let (request_id, applied) = match message {
            UiMessage::MarkNotGame { request_id, target } => (
                *request_id,
                self.store.dismiss(*target, now).map(|dismissal| {
                    self.next_purge = Some(
                        self.next_purge
                            .map_or(dismissal.until, |at| at.min(dismissal.until)),
                    );
                    Applied {
                        forget: dismissal.identities().map(str::to_owned).collect(),
                        undo: Some(self.undos.add(dismissal, now)),
                    }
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
                    .map(Applied::forget),
            ),
            UiMessage::RestoreDismissed {
                request_id,
                program_id,
            } => (
                *request_id,
                self.store
                    .restore_dismissed(*program_id)
                    .map(Applied::forget),
            ),
            UiMessage::Undo {
                request_id,
                undo_token,
            } => (*request_id, self.undo(undo_token, now)),
            _ => return None,
        };
        let outcome = match applied {
            Ok(Applied { forget, undo }) => {
                for identity in &forget {
                    self.recognizer.forget(identity);
                }
                // Un jeu dont le programme de tête est écarté prend la clé
                // d'un autre : la session du programme écarté se clôt.
                self.leads.retain(|_, key| !forget.contains(key));
                self.corrected = true;
                Outcome::Done { undo }
            }
            Err(Error::Refused(Refused::NotFound)) => Outcome::Failed(ErrorCode::NotFound),
            Err(Error::Refused(Refused::Invalid)) => Outcome::Failed(ErrorCode::Invalid),
            Err(e) => {
                report(format!("correction {request_id} : {e}"));
                Outcome::Failed(ErrorCode::Internal)
            }
        };
        Some(CommandResult {
            request_id,
            outcome,
        })
    }

    /// Un jeton échu, inconnu ou déjà servi est refusé. Après un échec de la
    /// base, il reste valable jusqu'à son échéance.
    fn undo(&mut self, token: &str, now: i64) -> tdj_store::Result<Applied> {
        let dismissal = self.undos.get(token, now).ok_or(Refused::Invalid)?;
        if !self.store.undo_dismissal(dismissal)? {
            return Err(Refused::Invalid.into());
        }
        let forget = dismissal.identities().map(str::to_owned).collect();
        self.undos.pending.remove(token);
        Ok(Applied { forget, undo: None })
    }

    /// Purge les échéances passées (FR-020), même celles d'un agent d'avant.
    /// Un échec est retenté une minute plus tard.
    pub(super) fn purge_due(&mut self, now: i64) {
        if self.next_purge.is_none_or(|at| now < at) {
            return;
        }
        let next = self
            .store
            .purge_expired(now)
            .and_then(|_| self.store.next_purge_at());
        match next {
            Ok(next) => self.next_purge = next,
            Err(e) => {
                report(e);
                self.next_purge = Some(now + PURGE_RETRY_MS);
            }
        }
    }
}

#[cfg(test)]
mod tests;
