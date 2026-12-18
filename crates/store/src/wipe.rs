//! « Tout effacer » (FR-026, data-model.md « Opérations et leurs effets ») :
//! toutes les tables sauf `setting` et `app_state`, sans délai d'annulation.
//!
//! La base est ensuite récrite et son journal WAL vidé : les données
//! effacées ne restent pas lisibles dans ses fichiers.

use crate::write::PRIOR_TIME_PENDING;
use crate::{ReadStore, Result, Store};

/// Les tables vidées, des feuilles vers le jeu, pour les clés étrangères.
const WIPED: [&str; 6] = [
    "session",
    "prior_time",
    "game_metadata",
    "game_source",
    "program",
    "game",
];

impl Store {
    /// Efface toutes les données hors réglages et état interne, dans une
    /// transaction. Les effacements en attente disparaissent avec le reste.
    pub fn wipe_all(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        for table in WIPED {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        // Un launcher encore illisible à l'import ne sera plus relu : son
        // temps reviendrait après l'effacement.
        tx.execute(
            "UPDATE app_state SET value = '' WHERE key = ?1",
            [PRIOR_TIME_PENDING],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Après [`Store::wipe_all`] : récrit la base sans ses pages libres, où
    /// restaient des données effacées ou remplacées bien avant, puis vide le
    /// journal, qui gardait les anciennes pages. Un échec ne défait pas
    /// l'effacement, déjà écrit.
    pub fn scrub(&mut self) -> Result<()> {
        self.conn.execute_batch("VACUUM")?;
        // Une lecture en cours de l'interface peut l'empêcher de vider le
        // journal : il le sera au prochain effacement.
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }
}

impl ReadStore {
    /// Il y a quelque chose à effacer : un jeu ou un programme, même écarté
    /// ou en attente d'effacement. Les sessions et les temps d'avant le
    /// suivi appartiennent toujours à l'un d'eux.
    pub fn has_data(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM game) OR EXISTS (SELECT 1 FROM program)",
            [],
            |row| row.get(0),
        )?)
    }
}

#[cfg(test)]
mod tests;
