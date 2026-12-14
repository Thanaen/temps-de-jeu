//! Corrections demandées par l'interface (T063, T066, contracts/ipc.md) :
//! `mark_not_game`, `mark_game`, `restore_dismissed`, `rename_game`,
//! `merge_games`, `split_game`, `delete_session`, `delete_game` et `undo`.
//!
//! La base fait l'écriture (`tdj_store::corrections`). L'agent garde les
//! jetons d'annulation, purge à l'échéance que la base retient (FR-020,
//! FR-023, FR-026), et oublie ce qu'il avait conclu des programmes touchés :
//! le sondage suivant les réexamine, ouvre ou clôt leurs sessions.

use std::collections::BTreeMap;

use tdj_core::clock::Clock;
use tdj_core::platform::{ActivitySource, Autostart, ForegroundSource, PowerEvents, ProcessSource};
use tdj_core::protocol::{CommandResult, ErrorCode, Outcome, UiMessage, Undo};
use tdj_store::{Erasure, Error, Refused};

use super::Agent;
use crate::report;

const PURGE_RETRY_MS: i64 = 60_000;

/// Effacements encore annulables, par jeton.
pub(super) struct Undos {
    /// Début de l'agent : un jeton d'un agent d'avant ne vaut rien ici.
    epoch: i64,
    next: u64,
    pending: BTreeMap<String, Erasure>,
}

impl Undos {
    pub(super) fn new(epoch: i64) -> Undos {
        Undos {
            epoch,
            next: 0,
            pending: BTreeMap::new(),
        }
    }

    fn add(&mut self, erasure: Erasure, now_ms: i64) -> Undo {
        self.pending.retain(|_, erasure| now_ms < erasure.until);
        self.next += 1;
        let undo = Undo {
            token: format!("u-{}-{}", self.epoch, self.next),
            until: erasure.until,
        };
        self.pending.insert(undo.token.clone(), erasure);
        undo
    }

    /// L'effacement du jeton, s'il est encore annulable à `now_ms`.
    fn get(&self, token: &str, now_ms: i64) -> Option<&Erasure> {
        self.pending
            .get(token)
            .filter(|erasure| now_ms < erasure.until)
    }
}

/// Une correction appliquée ; par défaut, rien à oublier ni à annuler (nom,
/// fusion).
#[derive(Default)]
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
                self.store
                    .dismiss(*target, now)
                    .map(|erasure| self.erased(erasure, now)),
            ),
            UiMessage::DeleteSession {
                request_id,
                session_id,
            } => (
                *request_id,
                self.store
                    .delete_session(*session_id, now)
                    .map(|erasure| self.erased(erasure, now)),
            ),
            UiMessage::DeleteGame {
                request_id,
                game_id,
            } => (
                *request_id,
                self.store
                    .delete_game(*game_id, now)
                    .map(|erasure| self.erased(erasure, now)),
            ),
            UiMessage::RenameGame {
                request_id,
                game_id,
                name,
            } => (
                *request_id,
                self.store
                    .rename_game(*game_id, name)
                    .map(|()| Applied::default()),
            ),
            UiMessage::MergeGames {
                request_id,
                source_id,
                target_id,
            } => (
                *request_id,
                self.store
                    .merge_games(*source_id, *target_id)
                    .map(|()| Applied::default()),
            ),
            UiMessage::SplitGame {
                request_id,
                game_id,
            } => (
                *request_id,
                self.store.split_game(*game_id).map(|()| Applied::default()),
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
                // d'un autre : la session du programme écarté se clôt. Le
                // sondage relit aussi le nom et le jeu en cours.
                self.leads.retain(|_, key| !forget.contains(key));
                // Une fusion ou une séparation change le jeu pour les stats
                // des programmes qui tournent : le sondage suivant les
                // regroupe avant d'écrire.
                self.names.clear();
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

    /// Un effacement appliqué : la purge est attendue à son échéance, et
    /// son jeton l'annule jusque-là.
    fn erased(&mut self, erasure: Erasure, now: i64) -> Applied {
        self.next_purge = Some(
            self.next_purge
                .map_or(erasure.until, |at| at.min(erasure.until)),
        );
        Applied {
            forget: erasure.identities().map(str::to_owned).collect(),
            undo: Some(self.undos.add(erasure, now)),
        }
    }

    /// Un jeton échu, inconnu ou déjà servi est refusé. Après un échec de la
    /// base, il reste valable jusqu'à son échéance.
    fn undo(&mut self, token: &str, now: i64) -> tdj_store::Result<Applied> {
        let erasure = self.undos.get(token, now).ok_or(Refused::Invalid)?;
        if !self.store.undo_erasure(erasure)? {
            return Err(Refused::Invalid.into());
        }
        let forget = erasure.identities().map(str::to_owned).collect();
        self.undos.pending.remove(token);
        Ok(Applied { forget, undo: None })
    }

    /// Purge les échéances passées (FR-020), même celles d'un agent d'avant.
    /// Un échec est retenté une minute plus tard.
    pub(super) fn purge_due(&mut self, now: i64) {
        if self.next_purge.is_none_or(|at| now < at) {
            return;
        }
        let purged = self
            .store
            .purge_expired(now)
            .and_then(|report| Ok((report, self.store.next_purge_at()?)));
        match purged {
            Ok((report, next)) => {
                self.next_purge = next;
                if report.programs_deleted > 0 {
                    self.drop_deleted_programs();
                }
            }
            Err(e) => {
                report(e);
                self.next_purge = Some(now + PURGE_RETRY_MS);
            }
        }
    }

    /// La purge a effacé des programmes suivis, avec leur jeu (FR-026) :
    /// l'agent oublie ce qu'il en avait conclu, et leur session ouverte, dont
    /// la ligne n'existe plus. Un programme qui tourne encore est détecté de
    /// nouveau au sondage suivant, et sa session repart de zéro.
    fn drop_deleted_programs(&mut self) {
        let store = &self.store;
        let gone = self
            .recognizer
            .forget_where(|identity| match store.program(identity) {
                Ok(program) => program.is_none(),
                // La décision tient ; la session suivra son cours.
                Err(e) => {
                    report(e);
                    false
                }
            });
        for key in &gone {
            self.tracker.forget(key);
            self.open.remove(key);
            self.unopened.remove(key);
        }
        self.leads.retain(|_, key| !gone.contains(key));
    }
}

#[cfg(test)]
mod game_tests;
#[cfg(test)]
mod tests;
