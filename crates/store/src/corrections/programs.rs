//! Corrections d'un programme (T063, data-model.md « Opérations et leurs
//! effets ») : « Ce n'est pas un jeu », « C'est un jeu », et retrait de la
//! liste des programmes écartés.

use rusqlite::{OptionalExtension, Transaction, params};
use tdj_core::identity::Title;
use tdj_core::model::{GameId, ProgramId, ProgramState, SourceKind};
use tdj_core::protocol::NotGameTarget;
use tdj_core::undo::purge_deadline;

use super::{Before, Erasure, GameRow, Refused, Sessions, game, mark_games, mark_sessions};
use crate::counted::game_programs;
use crate::write::game_for_title;
use crate::{Result, Store};

/// Programmes écartables d'un jeu : les siens et ceux des jeux fusionnés
/// dans celui-ci, qui s'affichent sous lui.
const GAME_PROGRAMS: &str = concat!(
    "SELECT id, identity, state, game_id, decided_by_user ",
    game_programs!()
);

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

impl Store {
    /// « Ce n'est pas un jeu » sur un jeu (FR-020) ou un programme suivi
    /// (FR-021) : programmes `dismissed`, tranchés par l'utilisateur, et
    /// leurs sessions, avec une échéance. Elles sortent aussitôt des stats ;
    /// à l'échéance, la purge les efface et réduit les programmes à leur nom
    /// (FR-042). Visé, un jeu prend aussi l'échéance, avec les jeux fusionnés
    /// dans le sien, comme pour « Supprimer le jeu ».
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
        let mut erasure = Erasure::new(purge_deadline(now_ms));
        let until = erasure.until;
        // Le jeu visé part comme un jeu supprimé, avec les jeux fusionnés
        // dans le sien : ses programmes peuvent n'être que les leurs (un jeu
        // importé d'un launcher), et il ne resterait alors qu'une coquille.
        if let NotGameTarget::Game { game_id } = target {
            erasure.marked.games = mark_games(&tx, game_id, until)?;
        }
        for program in &programs {
            tx.execute(
                "UPDATE program SET state = 'dismissed', decided_by_user = 1, purge_after = ?2
                 WHERE id = ?1",
                params![program.program.0, until],
            )?;
            let marked = mark_sessions(&tx, Sessions::OfProgram(program.program), until)?;
            erasure.marked.sessions.extend(marked);
        }
        tx.commit()?;
        erasure.dismissed = programs;
        Ok(erasure)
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
