//! Corrections d'un programme (T063, data-model.md « Opérations et leurs
//! effets ») : « Ce n'est pas un jeu », « C'est un jeu », annulation, et
//! retrait de la liste des programmes écartés. Celles d'un jeu (T066) sont
//! dans `games`.
//!
//! Chaque écriture se fait dans une transaction. L'annulation remet l'état
//! exact d'avant, que [`Erasure`] garde ; à l'échéance, la purge
//! (`purge.rs`) efface ce qui attendait.

use rusqlite::{OptionalExtension, Transaction, params};
use tdj_core::identity::Title;
use tdj_core::model::{GameId, ProgramId, ProgramState, SessionId, SourceKind};
use tdj_core::protocol::NotGameTarget;
use tdj_core::undo::purge_deadline;

use crate::write::game_for_title;
use crate::{Result, Store};

mod games;

/// Pourquoi une correction est refusée (contracts/ipc.md). Arrive comme
/// [`crate::Error::Refused`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// L'objet n'existe pas ou plus.
    NotFound,
    /// Contraire à l'état : déjà écarté, en attente de suppression…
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
    /// Lignes marquées de l'échéance sans changer d'état : l'annulation la
    /// retire. Celles qui attendaient déjà leur propre échéance n'y sont
    /// pas.
    games: Vec<GameId>,
    sessions: Vec<SessionId>,
    /// Échéance (millisecondes UTC).
    pub until: i64,
}

impl Erasure {
    /// Clés de reconnaissance des programmes écartés : l'agent oublie ce
    /// qu'il en avait conclu. Une suppression ne change pas ce que l'agent
    /// suit avant l'échéance : elle n'en a pas.
    pub fn identities(&self) -> impl Iterator<Item = &str> {
        self.dismissed
            .iter()
            .map(|program| program.identity.as_str())
    }
}

/// Programmes écartables d'un jeu : les siens et ceux des jeux fusionnés
/// dans celui-ci, qui s'affichent sous lui.
const GAME_PROGRAMS: &str = "SELECT id, identity, state, game_id, decided_by_user FROM program
     WHERE state <> 'dismissed' AND purge_after IS NULL
       AND game_id IN (SELECT id FROM game WHERE id = ?1 OR merged_into = ?1)";

fn before(row: &rusqlite::Row<'_>) -> rusqlite::Result<Before> {
    let state: String = row.get(2)?;
    Ok(Before {
        program: ProgramId(row.get(0)?),
        identity: row.get(1)?,
        state: ProgramState::parse(&state).expect("program.state contraint par le schéma"),
        game_id: row.get::<_, Option<i64>>(3)?.map(GameId),
        decided_by_user: row.get(4)?,
    })
}

/// Le programme `id` et son nom affiché. Absent, ou suivi dans un jeu qui
/// attend sa suppression (la purge l'efface avec lui) : `NotFound`. Écarté
/// pendant son délai d'annulation (il sera gardé, réduit à son nom), ou dans
/// un état hors de `allowed` : `Invalid`.
fn program(
    tx: &Transaction<'_>,
    id: ProgramId,
    allowed: &[ProgramState],
) -> Result<(Before, String)> {
    let found = tx
        .query_row(
            "SELECT p.id, p.identity, p.state, p.game_id, p.decided_by_user, p.display_name,
                    p.purge_after IS NOT NULL,
                    p.state <> 'dismissed' AND g.purge_after IS NOT NULL
             FROM program p LEFT JOIN game g ON g.id = p.game_id
             WHERE p.id = ?1",
            [id.0],
            |row| {
                Ok((
                    before(row)?,
                    row.get(5)?,
                    row.get::<_, bool>(6)?,
                    row.get::<_, bool>(7)?,
                ))
            },
        )
        .optional()?;
    match found {
        None | Some((_, _, _, true)) => Err(Refused::NotFound.into()),
        Some((program, _, pending, _)) if pending || !allowed.contains(&program.state) => {
            Err(Refused::Invalid.into())
        }
        Some((program, name, _, _)) => Ok((program, name)),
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
            "SELECT merged_into IS NOT NULL,
                    purge_after IS NOT NULL
                    OR (EXISTS (SELECT 1 FROM program
                                WHERE game_id = ?1 AND state = 'dismissed'
                                  AND purge_after IS NOT NULL)
                        AND NOT EXISTS (SELECT 1 FROM program
                                        WHERE game_id = ?1 AND state <> 'dismissed')
                        AND NOT EXISTS (SELECT 1 FROM session
                                        WHERE origin_game_id = ?1 AND purge_after IS NULL))
             FROM game WHERE id = ?1",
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

/// Pose l'échéance `until` sur les lignes de `table` que `filter` choisit
/// (avec `id` pour `?1`) et qui n'en attendent pas déjà une ; rend leurs
/// identifiants, pour l'annulation.
fn mark<T>(
    tx: &Transaction<'_>,
    table: &str,
    filter: &str,
    id: i64,
    until: i64,
    wrap: fn(i64) -> T,
) -> Result<Vec<T>> {
    let mut update = tx.prepare(&format!(
        "UPDATE {table} SET purge_after = ?2
         WHERE purge_after IS NULL AND ({filter}) RETURNING id"
    ))?;
    let ids = update
        .query_map(params![id, until], |row| row.get(0).map(wrap))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

impl Store {
    /// « Ce n'est pas un jeu » sur un jeu (FR-020) ou un programme suivi
    /// (FR-021) : programmes `dismissed`, tranchés par l'utilisateur, et
    /// leurs sessions, avec une échéance. Elles sortent aussitôt des stats ;
    /// à l'échéance, la purge les efface et réduit les programmes à leur nom
    /// (FR-042).
    pub fn dismiss(&mut self, target: NotGameTarget, now_ms: i64) -> Result<Erasure> {
        let tx = self.conn.transaction()?;
        let programs: Vec<Before> = match target {
            NotGameTarget::Game { game_id } => {
                match game(&tx, game_id)? {
                    GameRow::Shown => {}
                    GameRow::Merged => return Err(Refused::Invalid.into()),
                }
                tx.prepare(GAME_PROGRAMS)?
                    .query_map([game_id.0], before)?
                    .collect::<rusqlite::Result<_>>()?
            }
            NotGameTarget::Program { program_id } => {
                let tracked = [ProgramState::Game, ProgramState::Unrecognized];
                vec![program(&tx, program_id, &tracked)?.0]
            }
        };
        // Un jeu sans programme à écarter (temps antérieur seul) : rien à
        // faire ici, c'est « Supprimer le jeu » qui s'applique.
        if programs.is_empty() {
            return Err(Refused::Invalid.into());
        }
        let until = purge_deadline(now_ms);
        let mut sessions = Vec::new();
        for program in &programs {
            tx.execute(
                "UPDATE program SET state = 'dismissed', decided_by_user = 1, purge_after = ?2
                 WHERE id = ?1",
                params![program.program.0, until],
            )?;
            sessions.extend(mark(
                &tx,
                "session",
                "program_id = ?1",
                program.program.0,
                until,
                SessionId,
            )?);
        }
        tx.commit()?;
        Ok(Erasure {
            dismissed: programs,
            games: Vec::new(),
            sessions,
            until,
        })
    }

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
        let rows = [
            (
                "game",
                erasure.games.iter().map(|g| g.0).collect::<Vec<_>>(),
            ),
            ("session", erasure.sessions.iter().map(|s| s.0).collect()),
        ];
        for (table, ids) in rows {
            let mut unmark = tx.prepare(&format!(
                "UPDATE {table} SET purge_after = NULL WHERE id = ?1 AND purge_after = ?2"
            ))?;
            for id in ids {
                restored += unmark.execute(params![id, erasure.until])?;
            }
        }
        tx.commit()?;
        Ok(restored > 0)
    }

    /// « C'est un jeu » sur un programme non reconnu (FR-021) : il rejoint
    /// `game`, ou un nouveau jeu à son nom, et ses sessions déjà écrites
    /// prennent ce jeu pour origine : le temps observé entre dans les stats.
    /// Rend l'identité du programme.
    pub fn mark_game(
        &mut self,
        program_id: ProgramId,
        game_id: Option<GameId>,
        now_ms: i64,
    ) -> Result<String> {
        let tx = self.conn.transaction()?;
        let (found, name) = program(&tx, program_id, &[ProgramState::Unrecognized])?;
        let identity = found.identity;
        let game = match game_id {
            Some(id) => match game(&tx, id)? {
                GameRow::Shown => id,
                GameRow::Merged => return Err(Refused::Invalid.into()),
            },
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
            params![program_id.0, game.0],
        )?;
        tx.execute(
            "UPDATE session SET origin_game_id = ?2
             WHERE program_id = ?1 AND origin_game_id IS NULL",
            params![program_id.0, game.0],
        )?;
        tx.commit()?;
        Ok(identity)
    }

    /// Retire un programme de la liste des programmes écartés (FR-024) : il
    /// redevient non reconnu, sans jeu, et sera de nouveau proposé la
    /// prochaine fois qu'il tourne. La liste des non reconnus ne montre que
    /// les programmes vus tourner (`programs.rs`) : il n'y paraît pas avant.
    /// Il reste tranché par l'utilisateur : un catalogue qui le connaît ne
    /// le promeut pas en jeu (`promote_to_game`), c'est à lui de dire.
    /// Pendant le délai d'annulation, c'est l'annulation qui sert. Rend son
    /// identité.
    pub fn restore_dismissed(&mut self, program_id: ProgramId) -> Result<String> {
        let tx = self.conn.transaction()?;
        let (found, _) = program(&tx, program_id, &[ProgramState::Dismissed])?;
        // La purge a déjà effacé ses sessions ; le temps proposé sera celui
        // de ses prochains lancements.
        tx.execute("DELETE FROM session WHERE program_id = ?1", [program_id.0])?;
        tx.execute(
            "UPDATE program SET state = 'unrecognized', game_id = NULL, decided_by_user = 1,
                 purge_after = NULL
             WHERE id = ?1",
            [program_id.0],
        )?;
        tx.commit()?;
        Ok(found.identity)
    }
}
