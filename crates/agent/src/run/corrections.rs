//! Corrections demandées par l'interface (T063, T066, contracts/ipc.md) :
//! `mark_not_game`, `mark_game`, `restore_dismissed`, `rename_game`,
//! `merge_games`, `split_game`, `delete_session`, `delete_game` et `undo`,
//! puis `wipe_all`, qui ne s'annule pas.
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

/// Une correction sans rien à oublier ni à annuler.
impl From<()> for Applied {
    fn from((): ()) -> Applied {
        Applied::default()
    }
}

/// Une correction qui change la décision prise pour un programme, rendu
/// par son identité.
impl From<String> for Applied {
    fn from(identity: String) -> Applied {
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
        let request_id = message.request_id()?;
        let now = self.probe.clock.now().0;
        let applied = match message {
            UiMessage::MarkNotGame { target, .. } => {
                let erased = self.store.dismiss(*target, now);
                erased.map(|erasure| self.erased(erasure, now))
            }
            UiMessage::DeleteSession { session_id, .. } => {
                let erased = self.store.delete_session(*session_id, now);
                erased.map(|erasure| self.erased(erasure, now))
            }
            UiMessage::DeleteGame { game_id, .. } => {
                let erased = self.store.delete_game(*game_id, now);
                erased.map(|erasure| self.erased(erasure, now))
            }
            UiMessage::RenameGame { game_id, name, .. } => {
                self.store.rename_game(*game_id, name).map(Applied::from)
            }
            UiMessage::MergeGames {
                source_id,
                target_id,
                ..
            } => self
                .store
                .merge_games(*source_id, *target_id)
                .map(Applied::from),
            UiMessage::SplitGame { game_id, .. } => {
                self.store.split_game(*game_id).map(Applied::from)
            }
            UiMessage::MarkGame {
                program_id,
                game_id,
                ..
            } => self
                .store
                .mark_game(*program_id, *game_id, now)
                .map(Applied::from),
            UiMessage::RestoreDismissed { program_id, .. } => {
                self.store.restore_dismissed(*program_id).map(Applied::from)
            }
            UiMessage::Undo { undo_token, .. } => self.undo(undo_token, now),
            UiMessage::Hello(_)
            | UiMessage::WipeAll { .. }
            | UiMessage::SetSetting { .. }
            | UiMessage::RefreshMetadata { .. }
            | UiMessage::InstallUpdate { .. }
            | UiMessage::Quit { .. } => {
                debug_assert!(!message.is_correction(), "{message:?}");
                return None;
            }
        };
        // `commands::answer` laisse à `correct` ce que `is_correction`
        // désigne : les deux listes doivent s'accorder.
        debug_assert!(message.is_correction(), "{message:?}");
        let outcome = match applied {
            Ok(Applied { forget, undo }) => {
                // Leur session se clôt ou continue au sondage suivant, qui
                // les réexamine : leur ligne existe encore. Un jeu dont le
                // programme de tête est écarté prend la clé d'un autre
                // (`stats_game`).
                for identity in &forget {
                    self.recognizer.forget(identity);
                }
                // Une fusion ou une séparation change le jeu pour les stats
                // des programmes qui tournent : il est relu tout de suite,
                // pour que le sondage suivant les regroupe avant d'écrire.
                // Ce sondage relit le reste.
                self.reread_names();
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
        let purged = match self.store.purge_expired(now) {
            Ok(purged) => purged,
            Err(e) => {
                report(e);
                self.next_purge = Some(now + PURGE_RETRY_MS);
                return;
            }
        };
        // La purge est écrite : ce qu'elle a effacé s'oublie, même si la
        // lecture de l'échéance suivante échoue ensuite.
        for identity in &purged.deleted_identities {
            self.drop_program(identity);
        }
        self.next_purge = match self.store.next_purge_at() {
            Ok(next) => next,
            Err(e) => {
                report(e);
                Some(now + PURGE_RETRY_MS)
            }
        };
    }

    /// « Tout effacer » (FR-026) : la base est vidée, et l'agent oublie ce
    /// qu'il en avait conclu, effacements annulables compris. Le suivi
    /// continue : un jeu qui tourne est détecté de nouveau au sondage
    /// suivant, et sa session repart de zéro.
    pub fn wipe_all(&mut self) -> tdj_store::Result<()> {
        // Chaque champ est nommé : un champ ajouté à l'agent oblige à dire
        // s'il survit à l'effacement. Ce qui décrit le système reste ;
        // `today` et `unrecognized` sont relus au sondage, `corrected` levé.
        let Agent {
            probe: _,
            autostart: _,
            fullscreen: _,
            foreground: _,
            degraded: _,
            today: _,
            reread: _,
            unrecognized: _,
            store,
            tracker,
            recognizer,
            open,
            unopened,
            leads,
            names,
            grouping,
            undos,
            next_purge,
            corrected,
        } = self;
        store.wipe_all()?;
        if let Err(e) = store.scrub() {
            report(format!("tout effacer, nettoyage du fichier : {e}"));
        }
        recognizer.forget_all();
        tracker.forget_all();
        open.clear();
        unopened.clear();
        leads.clear();
        names.clear();
        grouping.clear();
        undos.pending.clear();
        *next_purge = None;
        *corrected = true;
        Ok(())
    }

    /// La purge a effacé le programme `key`, avec son jeu (FR-026) : l'agent
    /// oublie ce qu'il en avait conclu, et sa session ouverte, dont la ligne
    /// n'existe plus. S'il tourne encore, il est détecté de nouveau au
    /// sondage suivant, et sa session repart de zéro.
    fn drop_program(&mut self, key: &str) {
        self.recognizer.forget(key);
        self.tracker.forget(key);
        self.open.remove(key);
        self.unopened.remove(key);
        self.leads.retain(|_, lead| lead != key);
    }
}

#[cfg(test)]
mod tests;
