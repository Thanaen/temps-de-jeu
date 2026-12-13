//! Corrections d'un programme (T063, data-model.md « Opérations et leurs
//! effets ») : « Ce n'est pas un jeu », « C'est un jeu », annulation, et
//! retrait de la liste des programmes écartés.
//!
//! Chaque écriture se fait dans une transaction. L'annulation remet l'état
//! exact d'avant, que [`Dismissal`] garde ; à l'échéance, la purge
//! (`purge.rs`) efface les sessions des programmes écartés.

use rusqlite::{OptionalExtension, Transaction, params};
use tdj_core::identity::Title;
use tdj_core::model::{GameId, ProgramId, ProgramState, SessionId, SourceKind};
use tdj_core::protocol::NotGameTarget;
use tdj_core::undo::purge_deadline;

use crate::write::game_for_title;
use crate::{Result, Store};

/// Pourquoi une correction est refusée (contracts/ipc.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// L'objet n'existe pas ou plus.
    NotFound,
    /// Contraire à l'état : déjà écarté, en attente de suppression…
    Invalid,
}

/// Un programme tel qu'il était avant d'être écarté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Before {
    pub program: ProgramId,
    /// Clé de reconnaissance : l'agent oublie ce qu'il savait du programme.
    pub identity: String,
    state: ProgramState,
    game_id: Option<GameId>,
    decided_by_user: bool,
}

/// « Ce n'est pas un jeu » appliqué, annulable jusqu'à `until`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dismissal {
    pub programs: Vec<Before>,
    /// Sessions que l'écart a sorties des stats (celles qui ne l'étaient pas
    /// déjà, par une suppression en cours).
    sessions: Vec<SessionId>,
    /// Échéance (millisecondes UTC) : la purge efface alors les sessions.
    pub until: i64,
}

/// Programmes écartables d'un jeu : les siens et ceux des jeux fusionnés
/// dans celui-ci, qui s'affichent sous lui.
const GAME_PROGRAMS: &str = "SELECT id, identity, state, game_id, decided_by_user FROM program
     WHERE state <> 'dismissed' AND purge_after IS NULL
       AND game_id IN (SELECT id FROM game WHERE id = ?1 OR merged_into = ?1)";

/// Un programme, et s'il attend déjà sa suppression.
const PROGRAM: &str = "SELECT id, identity, state, game_id, decided_by_user,
            purge_after IS NOT NULL
     FROM program WHERE id = ?1";

fn before(row: &rusqlite::Row<'_>) -> rusqlite::Result<Before> {
    let state: String = row.get(2)?;
    Ok(Before {
        program: ProgramId(row.get(0)?),
        identity: row.get(1)?,
        state: ProgramState::parse(&state).unwrap_or(ProgramState::Dismissed),
        game_id: row.get::<_, Option<i64>>(3)?.map(GameId),
        decided_by_user: row.get(4)?,
    })
}

fn exists(tx: &Transaction<'_>, sql: &str, id: i64) -> Result<bool> {
    Ok(tx.query_row(sql, [id], |_| Ok(())).optional()?.is_some())
}

impl Store {
    /// « Ce n'est pas un jeu » sur un jeu (FR-020) ou un programme suivi
    /// (FR-021) : programmes `dismissed`, tranchés par l'utilisateur, et
    /// leurs sessions, avec une échéance. Elles sortent aussitôt des stats ;
    /// à l'échéance, la purge les efface et réduit les programmes à leur nom
    /// (FR-042).
    pub fn dismiss(
        &mut self,
        target: NotGameTarget,
        now_ms: i64,
    ) -> Result<std::result::Result<Dismissal, Refused>> {
        let tx = self.conn.transaction()?;
        let programs: Vec<Before> = match target {
            NotGameTarget::Game { game_id } => {
                if !exists(
                    &tx,
                    "SELECT 1 FROM game WHERE id = ?1 AND purge_after IS NULL",
                    game_id.0,
                )? {
                    return Ok(Err(Refused::NotFound));
                }
                tx.prepare(GAME_PROGRAMS)?
                    .query_map([game_id.0], before)?
                    .collect::<rusqlite::Result<_>>()?
            }
            NotGameTarget::Program { program_id } => {
                let Some((program, pending)) = tx
                    .query_row(PROGRAM, [program_id.0], |row| {
                        Ok((before(row)?, row.get(5)?))
                    })
                    .optional()?
                else {
                    return Ok(Err(Refused::NotFound));
                };
                if pending || program.state == ProgramState::Dismissed {
                    return Ok(Err(Refused::Invalid));
                }
                vec![program]
            }
        };
        // Un jeu sans programme à écarter (temps antérieur seul) : rien à
        // faire ici, c'est « Supprimer le jeu » qui s'applique.
        if programs.is_empty() {
            return Ok(Err(Refused::Invalid));
        }
        let until = purge_deadline(now_ms);
        let mut sessions = Vec::new();
        for program in &programs {
            tx.execute(
                "UPDATE program SET state = 'dismissed', decided_by_user = 1, purge_after = ?2
                 WHERE id = ?1",
                params![program.program.0, until],
            )?;
            let mut select =
                tx.prepare("SELECT id FROM session WHERE program_id = ?1 AND purge_after IS NULL")?;
            let ids = select.query_map([program.program.0], |row| row.get(0).map(SessionId))?;
            for id in ids {
                sessions.push(id?);
            }
            tx.execute(
                "UPDATE session SET purge_after = ?2 WHERE program_id = ?1 AND purge_after IS NULL",
                params![program.program.0, until],
            )?;
        }
        tx.commit()?;
        Ok(Ok(Dismissal {
            programs,
            sessions,
            until,
        }))
    }

    /// Annule [`Store::dismiss`] : chaque programme retrouve son état exact.
    /// Un programme qui n'est plus écarté avec cette échéance (purgé, ou
    /// changé depuis) n'est pas touché ; rend faux si aucun ne l'était plus.
    pub fn undo_dismissal(&mut self, dismissal: &Dismissal) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let mut restored = 0;
        for program in &dismissal.programs {
            restored += tx.execute(
                "UPDATE program SET state = ?2, game_id = ?3, decided_by_user = ?4,
                     purge_after = NULL
                 WHERE id = ?1 AND state = 'dismissed' AND purge_after = ?5",
                params![
                    program.program.0,
                    program.state.as_str(),
                    program.game_id.map(|g| g.0),
                    program.decided_by_user,
                    dismissal.until,
                ],
            )?;
        }
        if restored > 0 {
            for session in &dismissal.sessions {
                tx.execute(
                    "UPDATE session SET purge_after = NULL WHERE id = ?1 AND purge_after = ?2",
                    params![session.0, dismissal.until],
                )?;
            }
        }
        tx.commit()?;
        Ok(restored > 0)
    }

    /// « C'est un jeu » sur un programme non reconnu (FR-021) : il rejoint
    /// `game`, ou un nouveau jeu à son nom, et ses sessions déjà écrites
    /// prennent ce jeu pour origine : le temps observé entre dans les stats.
    /// Rend l'identité du programme et son jeu.
    pub fn mark_game(
        &mut self,
        program: ProgramId,
        game: Option<GameId>,
        now_ms: i64,
    ) -> Result<std::result::Result<(String, GameId), Refused>> {
        let tx = self.conn.transaction()?;
        let Some((found, name, pending)) = tx
            .query_row(
                "SELECT id, identity, state, game_id, decided_by_user, display_name,
                        purge_after IS NOT NULL
                 FROM program WHERE id = ?1",
                [program.0],
                |row| {
                    Ok((
                        before(row)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, bool>(6)?,
                    ))
                },
            )
            .optional()?
        else {
            return Ok(Err(Refused::NotFound));
        };
        let identity = found.identity;
        if found.state != ProgramState::Unrecognized || pending {
            return Ok(Err(Refused::Invalid));
        }
        let game = match game {
            Some(game) => {
                if !exists(
                    &tx,
                    "SELECT 1 FROM game WHERE id = ?1 AND purge_after IS NULL",
                    game.0,
                )? {
                    return Ok(Err(Refused::NotFound));
                }
                game
            }
            None => game_for_title(
                &tx,
                &Title {
                    name,
                    source: SourceKind::Manual,
                    external_id: identity.clone(),
                },
                now_ms,
            )?,
        };
        tx.execute(
            "UPDATE program SET state = 'game', game_id = ?2, decided_by_user = 1 WHERE id = ?1",
            params![program.0, game.0],
        )?;
        tx.execute(
            "UPDATE session SET origin_game_id = ?2
             WHERE program_id = ?1 AND origin_game_id IS NULL",
            params![program.0, game.0],
        )?;
        tx.commit()?;
        Ok(Ok((identity, game)))
    }

    /// Retire un programme de la liste des programmes écartés (FR-024) : sa
    /// ligne disparaît, il sera de nouveau proposé la prochaine fois qu'il
    /// tourne. Pendant le délai d'annulation, c'est l'annulation qui sert.
    /// Rend son identité.
    pub fn restore_dismissed(
        &mut self,
        program: ProgramId,
    ) -> Result<std::result::Result<String, Refused>> {
        let tx = self.conn.transaction()?;
        let Some((found, pending)) = tx
            .query_row(PROGRAM, [program.0], |row| Ok((before(row)?, row.get(5)?)))
            .optional()?
        else {
            return Ok(Err(Refused::NotFound));
        };
        let identity = found.identity;
        if found.state != ProgramState::Dismissed || pending {
            return Ok(Err(Refused::Invalid));
        }
        tx.execute("DELETE FROM session WHERE program_id = ?1", [program.0])?;
        tx.execute("DELETE FROM program WHERE id = ?1", [program.0])?;
        tx.commit()?;
        Ok(Ok(identity))
    }
}
