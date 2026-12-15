//! « Tout effacer » (FR-026, data-model.md « Opérations et leurs effets ») :
//! toutes les tables sauf `setting` et `app_state`, sans délai d'annulation.
//!
//! Les pages libérées sont mises à zéro et le journal WAL vidé : les données
//! effacées ne restent pas lisibles dans les fichiers de la base.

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
        self.conn.pragma_update(None, "secure_delete", true)?;
        let wiped = self.wipe_tables();
        self.conn.pragma_update(None, "secure_delete", false)?;
        wiped?;
        // Le point de contrôle recopie les pages mises à zéro dans la base
        // et vide le journal, qui gardait les anciennes. Une lecture en cours
        // de l'interface peut l'empêcher d'aller au bout : les points de
        // contrôle suivants le feront.
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    fn wipe_tables(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        for table in WIPED {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.commit()?;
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
