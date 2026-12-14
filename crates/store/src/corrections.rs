//! Corrections de l'utilisateur (data-model.md « Opérations et leurs
//! effets ») : celles d'un programme (T063) dans `programs`, celles d'un jeu
//! (T066) dans `games`. Ici, ce qu'elles partagent : la règle de refus,
//! l'effacement annulable et son annulation.
//!
//! Chaque écriture se fait dans une transaction. L'annulation remet l'état
//! exact d'avant, que [`Erasure`] garde ; à l'échéance, la purge
//! (`purge.rs`) efface ce qui attendait.

use rusqlite::{OptionalExtension, Transaction, params};
use tdj_core::model::{GameId, ProgramId, ProgramState, SessionId};

use crate::counted::{awaits_erasure, under_game};
use crate::{Result, Store};

mod games;
mod programs;

/// Pourquoi une correction est refusée (contracts/ipc.md). Arrive comme
/// [`crate::Error::Refused`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// L'objet n'existe pas, ou attend d'être effacé.
    NotFound,
    /// Contraire à l'état de l'objet, qui existe : jeu fusionné, session
    /// ouverte, programme écarté pendant son délai…
    Invalid,
}

/// Un programme tel qu'il était avant d'être écarté.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Before {
    program: ProgramId,
    identity: String,
    state: ProgramState,
    game_id: Option<GameId>,
    decided_by_user: bool,
}

/// Un effacement annulable jusqu'à `until` : « Ce n'est pas un jeu »
/// (FR-020, FR-021), « Supprimer la session » (FR-023) ou « Supprimer le
/// jeu » (FR-026). Les lignes touchées portent l'échéance `until` ; à
/// l'échéance, la purge (`purge.rs`) les efface avec ce qui en dépend.
/// L'annulation remet l'état exact d'avant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erasure {
    /// Programmes écartés, avec leur état d'avant.
    dismissed: Vec<Before>,
    marked: Marked,
    /// Échéance (millisecondes UTC).
    pub until: i64,
}

/// Lignes marquées de l'échéance sans changer d'état : l'annulation la
/// retire. Celles qui attendaient déjà leur propre échéance n'y sont pas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Marked {
    games: Vec<GameId>,
    sessions: Vec<SessionId>,
}

impl Erasure {
    /// Un effacement qui n'a encore rien touché.
    fn new(until: i64) -> Erasure {
        Erasure {
            dismissed: Vec::new(),
            marked: Marked::default(),
            until,
        }
    }

    /// Clés de reconnaissance des programmes écartés : l'agent oublie ce
    /// qu'il en avait conclu. Une suppression ne change pas ce que l'agent
    /// suit avant l'échéance : elle n'en a pas.
    pub fn identities(&self) -> impl Iterator<Item = &str> {
        self.dismissed
            .iter()
            .map(|program| program.identity.as_str())
    }
}

/// Un jeu que vise une correction, tel que l'utilisateur le voit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GameRow {
    /// Affiché à son nom.
    Shown,
    /// Fusionné : il ne s'affiche que sous le jeu qui l'a absorbé, et seul
    /// « Séparer » le vise.
    Merged,
}

/// Le jeu `id`. Absent ou en attente de suppression : `NotFound`, décidé ici
/// pour toutes les corrections. Attend sa suppression un jeu qui porte une
/// échéance, ou dont tous les programmes sont écartés pendant leur délai
/// d'annulation : la purge l'efface avec eux (`purge.rs`), et ce qu'on lui
/// ferait d'ici là serait perdu.
fn game(tx: &Transaction<'_>, id: GameId) -> Result<GameRow> {
    let found: Option<(bool, bool)> = tx
        .query_row(
            concat!(
                "SELECT g.merged_into IS NOT NULL, ",
                awaits_erasure!("g"),
                " FROM game g WHERE g.id = ?1"
            ),
            [id.0],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match found {
        None | Some((_, true)) => Err(Refused::NotFound.into()),
        Some((false, false)) => Ok(GameRow::Shown),
        Some((true, false)) => Ok(GameRow::Merged),
    }
}

/// Sessions sur lesquelles un effacement pose son échéance.
#[derive(Debug, Clone, Copy)]
enum Sessions {
    One(SessionId),
    OfProgram(ProgramId),
}

/// Pose l'échéance `until` sur les sessions choisies qui n'en attendent pas
/// déjà une ; rend leurs identifiants, pour l'annulation.
fn mark_sessions(tx: &Transaction<'_>, sessions: Sessions, until: i64) -> Result<Vec<SessionId>> {
    let (sql, id) = match sessions {
        Sessions::One(session) => (
            "UPDATE session SET purge_after = ?2
             WHERE purge_after IS NULL AND id = ?1 RETURNING id",
            session.0,
        ),
        Sessions::OfProgram(program) => (
            "UPDATE session SET purge_after = ?2
             WHERE purge_after IS NULL AND program_id = ?1 RETURNING id",
            program.0,
        ),
    };
    let ids = tx
        .prepare(sql)?
        .query_map(params![id, until], |row| row.get(0).map(SessionId))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// Pose l'échéance `until` sur le jeu `id` et sur les jeux fusionnés dans
/// le sien, qui s'affichent sous lui ; rend leurs identifiants, pour
/// l'annulation.
fn mark_games(tx: &Transaction<'_>, id: GameId, until: i64) -> Result<Vec<GameId>> {
    let ids = tx
        .prepare(concat!(
            "UPDATE game SET purge_after = ?2 WHERE purge_after IS NULL AND id IN ",
            under_game!(),
            " RETURNING id"
        ))?
        .query_map(params![id.0, until], |row| row.get(0).map(GameId))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

impl Store {
    /// Annule un effacement : chaque ligne retrouve son état exact. Une ligne
    /// qui n'attend plus cette échéance (purgée entre-temps) n'est pas
    /// touchée ; rend faux si aucune ne l'attendait plus.
    pub fn undo_erasure(&mut self, erasure: &Erasure) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let mut restored = 0;
        for program in &erasure.dismissed {
            restored += tx.execute(
                "UPDATE program SET state = ?2, game_id = ?3, decided_by_user = ?4,
                     purge_after = NULL
                 WHERE id = ?1 AND state = 'dismissed' AND purge_after = ?5",
                params![
                    program.program.0,
                    program.state.as_str(),
                    program.game_id.map(|g| g.0),
                    program.decided_by_user,
                    erasure.until,
                ],
            )?;
        }
        for game in &erasure.marked.games {
            restored += tx.execute(
                "UPDATE game SET purge_after = NULL WHERE id = ?1 AND purge_after = ?2",
                params![game.0, erasure.until],
            )?;
        }
        for session in &erasure.marked.sessions {
            restored += tx.execute(
                "UPDATE session SET purge_after = NULL WHERE id = ?1 AND purge_after = ?2",
                params![session.0, erasure.until],
            )?;
        }
        tx.commit()?;
        Ok(restored > 0)
    }
}
