//! Corrections d'un jeu (T066, data-model.md « Opérations et leurs effets ») :
//! renommer (FR-022), fusionner et séparer (FR-025), supprimer une session
//! (FR-023) ou un jeu (FR-026).
//!
//! Un jeu fusionné ne s'affiche que sous le jeu qui l'a absorbé : seul
//! « Séparer » le vise. Les autres corrections le refusent (`Invalid`).
//! Un jeu absent ou qui attend sa suppression est refusé (`NotFound`) :
//! c'est `super::game` qui le décide.

use rusqlite::{OptionalExtension, params};
use tdj_core::model::{GameId, SessionId};
use tdj_core::undo::purge_deadline;

use super::{Erasure, GameRow, Refused, Sessions, game, mark_sessions};
use crate::counted::under_game;
use crate::{Result, Store};

impl Store {
    /// Renomme un jeu (FR-022). Le nom est pris sans les espaces qui
    /// l'entourent ; vide, le jeu reprend le nom officiel ou détecté
    /// (contracts/ipc.md). Non annulable : on renomme de nouveau.
    pub fn rename_game(&mut self, id: GameId, name: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        match game(&tx, id)? {
            GameRow::Shown => {}
            GameRow::Merged => return Err(Refused::Invalid.into()),
        }
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        tx.execute(
            "UPDATE game SET custom_name = ?2 WHERE id = ?1",
            params![id.0, name],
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
        match (game(&tx, source)?, game(&tx, target)?) {
            (GameRow::Shown, GameRow::Shown) if source != target => {}
            _ => return Err(Refused::Invalid.into()),
        }
        tx.execute(
            concat!(
                "UPDATE game SET merged_into = ?2 WHERE id IN ",
                under_game!()
            ),
            params![source.0, target.0],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Défait la fusion de `game` (FR-025) : il retrouve ses sessions, son
    /// nom et sa jaquette. Refusé s'il n'est pas fusionné (`Invalid`).
    pub fn split_game(&mut self, id: GameId) -> Result<()> {
        let tx = self.conn.transaction()?;
        match game(&tx, id)? {
            GameRow::Merged => {}
            GameRow::Shown => return Err(Refused::Invalid.into()),
        }
        tx.execute("UPDATE game SET merged_into = NULL WHERE id = ?1", [id.0])?;
        tx.commit()?;
        Ok(())
    }

    /// Supprime une session close (FR-023) : elle sort aussitôt des stats,
    /// et la purge l'efface à l'échéance. Une session absente, ou qui attend
    /// déjà d'être effacée, avec son jeu ou seule, est refusée (`NotFound`) ;
    /// une session ouverte aussi (`Invalid`) : le suivi la mesure encore.
    pub fn delete_session(&mut self, session: SessionId, now_ms: i64) -> Result<Erasure> {
        let tx = self.conn.transaction()?;
        let found: Option<(bool, bool)> = tx
            .query_row(
                "SELECT s.purge_after IS NOT NULL OR g.purge_after IS NOT NULL, s.is_open
                 FROM session s LEFT JOIN game g ON g.id = s.origin_game_id
                 WHERE s.id = ?1",
                [session.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match found {
            None | Some((true, _)) => return Err(Refused::NotFound.into()),
            Some((false, true)) => return Err(Refused::Invalid.into()),
            Some((false, false)) => {}
        }
        let mut erasure = Erasure::new(purge_deadline(now_ms));
        erasure.marked.sessions = mark_sessions(&tx, Sessions::One(session), erasure.until)?;
        tx.commit()?;
        Ok(erasure)
    }

    /// Supprime un jeu avec tout son historique (FR-026) : lui et les jeux
    /// fusionnés dans le sien, qui s'affichent sous lui, prennent l'échéance.
    /// Leurs sessions sortent aussitôt des stats avec eux (`counted.rs`), y
    /// compris celles qui s'ouvrent pendant le délai ; à l'échéance, la purge
    /// efface le tout, programmes compris : ils seront de nouveau détectés
    /// s'ils tournent, et une session ouverte repart de zéro.
    pub fn delete_game(&mut self, id: GameId, now_ms: i64) -> Result<Erasure> {
        let tx = self.conn.transaction()?;
        match game(&tx, id)? {
            GameRow::Shown => {}
            GameRow::Merged => return Err(Refused::Invalid.into()),
        }
        let mut erasure = Erasure::new(purge_deadline(now_ms));
        erasure.marked.games = tx
            .prepare(concat!(
                "UPDATE game SET purge_after = ?2 WHERE purge_after IS NULL AND id IN ",
                under_game!(),
                " RETURNING id"
            ))?
            .query_map(params![id.0, erasure.until], |row| row.get(0).map(GameId))?
            .collect::<rusqlite::Result<_>>()?;
        tx.commit()?;
        Ok(erasure)
    }
}
