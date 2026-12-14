//! Corrections d'un jeu (T066, data-model.md « Opérations et leurs effets ») :
//! renommer (FR-022), fusionner et séparer (FR-025), supprimer une session
//! (FR-023) ou un jeu (FR-026).
//!
//! Un jeu fusionné ne s'affiche que sous le jeu qui l'a absorbé : seul
//! « Séparer » le vise. Les autres corrections le refusent (`Invalid`).

use rusqlite::{OptionalExtension, Transaction, params};
use tdj_core::model::{GameId, SessionId};
use tdj_core::undo::purge_deadline;

use super::{Erasure, Refused, mark};
use crate::{Result, Store};

/// Le jeu `game` existe et n'attend pas sa suppression (sinon `NotFound`) ;
/// rend le jeu où il a été fusionné, s'il l'a été.
fn merged_into(tx: &Transaction<'_>, game: GameId) -> Result<Option<GameId>> {
    tx.query_row(
        "SELECT merged_into FROM game WHERE id = ?1 AND purge_after IS NULL",
        [game.0],
        |row| row.get::<_, Option<i64>>(0),
    )
    .optional()?
    .map(|merged| merged.map(GameId))
    .ok_or(Refused::NotFound.into())
}

/// Le jeu `game` existe, n'attend pas sa suppression (`NotFound`) et
/// s'affiche à son nom : il n'est pas fusionné (`Invalid`).
fn shown_game(tx: &Transaction<'_>, game: GameId) -> Result<()> {
    match merged_into(tx, game)? {
        None => Ok(()),
        Some(_) => Err(Refused::Invalid.into()),
    }
}

impl Store {
    /// Renomme un jeu (FR-022). Le nom est pris sans les espaces qui
    /// l'entourent ; vide, le jeu reprend le nom officiel ou détecté
    /// (contracts/ipc.md). Non annulable : on renomme de nouveau.
    pub fn rename_game(&mut self, game: GameId, name: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        shown_game(&tx, game)?;
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        tx.execute(
            "UPDATE game SET custom_name = ?2 WHERE id = ?1",
            params![game.0, name],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Fusionne `source` dans `target` (FR-025) : les sessions de `source`
    /// comptent pour `target`, et gardent leur jeu d'origine pour que
    /// « Séparer » les rende. Les jeux déjà fusionnés dans `source` passent
    /// dans `target` : une seule profondeur (data-model.md), et chacun se
    /// sépare à part. Refusé vers soi-même, depuis ou vers un jeu fusionné
    /// (`Invalid`), ou si l'un des deux n'existe pas ou attend sa
    /// suppression (`NotFound`).
    pub fn merge_games(&mut self, source: GameId, target: GameId) -> Result<()> {
        let tx = self.conn.transaction()?;
        shown_game(&tx, source)?;
        shown_game(&tx, target)?;
        if source == target {
            return Err(Refused::Invalid.into());
        }
        tx.execute(
            "UPDATE game SET merged_into = ?2 WHERE id = ?1 OR merged_into = ?1",
            params![source.0, target.0],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Défait la fusion de `game` (FR-025) : il retrouve ses sessions, son
    /// nom et sa jaquette. Refusé s'il n'est pas fusionné (`Invalid`).
    pub fn split_game(&mut self, game: GameId) -> Result<()> {
        let tx = self.conn.transaction()?;
        if merged_into(&tx, game)?.is_none() {
            return Err(Refused::Invalid.into());
        }
        tx.execute("UPDATE game SET merged_into = NULL WHERE id = ?1", [game.0])?;
        tx.commit()?;
        Ok(())
    }

    /// Supprime une session close (FR-023) : elle sort aussitôt des stats,
    /// et la purge l'efface à l'échéance. Une session ouverte est refusée
    /// (`Invalid`) : le suivi la mesure encore.
    pub fn delete_session(&mut self, session: SessionId, now_ms: i64) -> Result<Erasure> {
        let tx = self.conn.transaction()?;
        let pending: Option<bool> = tx
            .query_row(
                "SELECT purge_after IS NOT NULL OR is_open FROM session WHERE id = ?1",
                [session.0],
                |row| row.get(0),
            )
            .optional()?;
        match pending {
            None => return Err(Refused::NotFound.into()),
            Some(true) => return Err(Refused::Invalid.into()),
            Some(false) => {}
        }
        let until = purge_deadline(now_ms);
        let sessions = mark(&tx, "session", "id = ?1", session.0, until, SessionId)?;
        tx.commit()?;
        Ok(Erasure {
            dismissed: Vec::new(),
            games: Vec::new(),
            sessions,
            until,
        })
    }

    /// Supprime un jeu avec tout son historique (FR-026) : lui et les jeux
    /// fusionnés dans le sien, qui s'affichent sous lui, prennent l'échéance.
    /// Leurs sessions sortent aussitôt des stats avec eux (`counted.rs`), y
    /// compris celles qui s'ouvrent pendant le délai ; à l'échéance, la purge
    /// efface le tout, programmes compris : ils seront de nouveau détectés
    /// s'ils tournent, et une session ouverte repart de zéro.
    pub fn delete_game(&mut self, game: GameId, now_ms: i64) -> Result<Erasure> {
        let tx = self.conn.transaction()?;
        shown_game(&tx, game)?;
        let until = purge_deadline(now_ms);
        let games = mark(
            &tx,
            "game",
            "id = ?1 OR merged_into = ?1",
            game.0,
            until,
            GameId,
        )?;
        tx.commit()?;
        Ok(Erasure {
            dismissed: Vec::new(),
            games,
            sessions: Vec::new(),
            until,
        })
    }
}
