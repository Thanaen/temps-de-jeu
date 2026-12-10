//! La bibliothèque : tous les jeux suivis, pour l'onglet Jeux (T051,
//! FR-013).
//!
//! Un jeu fusionné dans un autre n'y est pas : son temps, son temps d'avant
//! le suivi et son nom passent au jeu où il a été fusionné. Un jeu en cours
//! d'effacement n'y est pas non plus. Le temps est le temps actif des
//! sessions comptées, comme sur l'accueil ; le temps importé des launchers
//! reste à part (FR-032).

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use rusqlite::types::Type;
use tdj_core::model::GameId;

use crate::counted::{COUNTED_FROM, GAME_NAME};
use crate::stats::{conversion, millis};
use crate::{ReadStore, Result};

/// Un jeu de la bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryGame {
    pub id: GameId,
    pub name: String,
    /// Temps actif de toutes ses sessions comptées.
    pub active: Duration,
    /// Début de sa dernière session (heure murale locale), `None` s'il n'en
    /// a aucune.
    pub last_session: Option<DateTime>,
    /// Temps importé des launchers, à part (FR-032).
    pub before_tracking: Duration,
    /// Noms des jeux fusionnés dans celui-ci : la recherche les trouve aussi
    /// (design-system.md, « Défaire une fusion »).
    pub absorbed: Vec<String>,
}

/// Les deux tris de l'onglet Jeux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryOrder {
    /// Du plus joué au moins joué.
    #[default]
    Time,
    /// De la session la plus récente à la plus ancienne, les jeux sans
    /// session à la fin.
    LastSession,
}

impl LibraryOrder {
    /// À égalité, par nom puis par identifiant : l'ordre ne change pas d'une
    /// lecture à l'autre.
    pub fn sort(self, games: &mut [LibraryGame]) {
        match self {
            LibraryOrder::Time => games.sort_by(|a, b| {
                b.active
                    .cmp(&a.active)
                    .then_with(|| a.name.cmp(&b.name))
                    .then_with(|| a.id.0.cmp(&b.id.0))
            }),
            LibraryOrder::LastSession => games.sort_by(|a, b| {
                Reverse(a.last_session)
                    .cmp(&Reverse(b.last_session))
                    .then_with(|| a.name.cmp(&b.name))
                    .then_with(|| a.id.0.cmp(&b.id.0))
            }),
        }
    }
}

impl ReadStore {
    /// Tous les jeux suivis, du plus joué au moins joué, dans une seule
    /// transaction de lecture.
    pub fn library(&self) -> Result<Vec<LibraryGame>> {
        let snapshot = self.conn.unchecked_transaction()?;
        let mut games = self.library_games()?;
        let mut absorbed = self.absorbed_names()?;
        for game in &mut games {
            game.absorbed = absorbed.remove(&game.id.0).unwrap_or_default();
        }
        snapshot.commit()?;
        LibraryOrder::Time.sort(&mut games);
        Ok(games)
    }

    fn library_games(&self) -> Result<Vec<LibraryGame>> {
        let mut statement = self.conn.prepare(&format!(
            "WITH played AS (
                 SELECT t.id AS game_id, SUM(s.active_ms) AS active_ms,
                        MAX(s.started_at + s.utc_offset_min * 60000) AS last_wall_ms
                 {COUNTED_FROM}
                 GROUP BY t.id),
             before AS (
                 SELECT COALESCE(g.merged_into, g.id) AS game_id, SUM(p.total_ms) AS total_ms
                 FROM prior_time p JOIN game g ON g.id = p.game_id
                 WHERE g.purge_after IS NULL
                 GROUP BY 1)
             SELECT t.id, {GAME_NAME}, COALESCE(played.active_ms, 0), played.last_wall_ms,
                    COALESCE(before.total_ms, 0)
             FROM game t
             LEFT JOIN game_metadata md ON md.game_id = t.id
             LEFT JOIN played ON played.game_id = t.id
             LEFT JOIN before ON before.game_id = t.id
             WHERE t.merged_into IS NULL AND t.purge_after IS NULL"
        ))?;
        let rows = statement.query_map([], |row| {
            let last: Option<i64> = row.get(3)?;
            Ok(LibraryGame {
                id: GameId(row.get(0)?),
                name: row.get(1)?,
                active: millis(row.get(2)?),
                last_session: last.map(wall).transpose()?,
                before_tracking: millis(row.get(4)?),
                absorbed: Vec::new(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Les noms des jeux fusionnés, par jeu où ils l'ont été.
    fn absorbed_names(&self) -> Result<HashMap<i64, Vec<String>>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT g.merged_into, {GAME_NAME}
             FROM game g
             JOIN game t ON t.id = g.id
             LEFT JOIN game_metadata md ON md.game_id = t.id
             WHERE g.merged_into IS NOT NULL AND g.purge_after IS NULL
             ORDER BY g.id"
        ))?;
        let mut names: HashMap<i64, Vec<String>> = HashMap::new();
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        for row in rows {
            let (target, name): (i64, String) = row?;
            names.entry(target).or_default().push(name);
        }
        Ok(names)
    }
}

/// Une heure murale telle que la base l'écrit (`started_at +
/// utc_offset_min`, comme si le décalage local était UTC).
fn wall(ms: i64) -> rusqlite::Result<DateTime> {
    Timestamp::from_millisecond(ms)
        .map(|at| TimeZone::UTC.to_datetime(at))
        .map_err(|e| conversion(3, Type::Integer, e))
}

#[cfg(test)]
mod tests;
