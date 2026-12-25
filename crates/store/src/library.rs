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
use tdj_core::format::search_key;
use tdj_core::model::GameId;

use crate::counted::{COUNTED_FROM, GAME_NAME, awaits_erasure};
use crate::stats::{millis, timestamp, wall_time};
use crate::{ReadStore, Result};

/// Un jeu de la bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryGame {
    pub id: GameId,
    pub name: String,
    /// Temps actif de toutes ses sessions comptées.
    pub active: Duration,
    /// Sa dernière session, `None` s'il n'en a aucune.
    pub last_session: Option<LastSession>,
    /// Temps importé des launchers, à part (FR-032).
    pub before_tracking: Duration,
    /// Les jeux fusionnés dans celui-ci : la recherche les trouve aussi par
    /// leur nom (design-system.md, « Défaire une fusion »).
    pub absorbed: Vec<AbsorbedGame>,
}

/// Un jeu fusionné dans un autre : « Séparer » le vise par son identifiant
/// et le nomme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbsorbedGame {
    pub id: GameId,
    /// Son nom à lui, pas celui du jeu qui l'a absorbé.
    pub name: String,
}

/// Début d'une dernière session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LastSession {
    /// L'instant : l'ordre des sessions, même jouées sous deux fuseaux.
    pub at: Timestamp,
    /// L'heure murale où elle a commencé : ce que l'écran écrit.
    pub wall: DateTime,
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
    /// À égalité, par nom sans casse ni accents (« Écho » avant « Fable »),
    /// puis par identifiant : l'ordre ne change pas d'une lecture à l'autre.
    pub fn sort(self, games: &mut [LibraryGame]) {
        match self {
            LibraryOrder::Time => games.sort_by_cached_key(|game| {
                (Reverse(game.active), search_key(&game.name), game.id.0)
            }),
            LibraryOrder::LastSession => games.sort_by_cached_key(|game| {
                (
                    Reverse(game.last_session.map(|last| last.at)),
                    search_key(&game.name),
                    game.id.0,
                )
            }),
        }
    }
}

impl ReadStore {
    /// Tous les jeux suivis, dans une seule transaction de lecture, sans
    /// ordre : l'écran choisit le sien ([`LibraryOrder`]).
    pub fn library(&self) -> Result<Vec<LibraryGame>> {
        let snapshot = self.conn.unchecked_transaction()?;
        let mut games = self.library_games()?;
        let mut absorbed = self.absorbed_games(None)?;
        for game in &mut games {
            game.absorbed = absorbed.remove(&game.id).unwrap_or_default();
        }
        snapshot.commit()?;
        Ok(games)
    }

    /// La bibliothèque a un autre jeu que `game`. S'arrête au premier trouvé,
    /// sans lire de session.
    pub fn has_other_game(&self, game: GameId) -> Result<bool> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM game t
                                WHERE t.id <> ?1 AND t.merged_into IS NULL AND NOT {ERASING})",
                ERASING = awaits_erasure!("t")
            ),
            [game.0],
            |row| row.get(0),
        )?)
    }

    fn library_games(&self) -> Result<Vec<LibraryGame>> {
        let mut statement = self.conn.prepare(&format!(
            "WITH played AS (
                 -- Avec un seul MAX, SQLite prend les colonnes nues
                 -- (le décalage) dans la ligne de ce maximum.
                 SELECT t.id AS game_id, SUM(s.active_ms) AS active_ms,
                        MAX(s.started_at) AS last_at, s.utc_offset_min AS last_offset
                 {COUNTED_FROM}
                 GROUP BY t.id),
             before AS (
                 SELECT COALESCE(g.merged_into, g.id) AS game_id, SUM(p.total_ms) AS total_ms
                 FROM prior_time p JOIN game g ON g.id = p.game_id
                 WHERE g.purge_after IS NULL
                 GROUP BY 1)
             SELECT t.id, {GAME_NAME}, COALESCE(played.active_ms, 0),
                    COALESCE(before.total_ms, 0), played.last_at, played.last_offset
             FROM game t
             LEFT JOIN game_metadata md ON md.game_id = t.id
             LEFT JOIN played ON played.game_id = t.id
             LEFT JOIN before ON before.game_id = t.id
             WHERE t.merged_into IS NULL AND NOT {ERASING}",
            ERASING = awaits_erasure!("t")
        ))?;
        let rows = statement.query_map([], |row| {
            let last: Option<(i64, i64)> = match (row.get(4)?, row.get(5)?) {
                (Some(at), Some(offset)) => Some((at, offset)),
                _ => None,
            };
            Ok(LibraryGame {
                id: GameId(row.get(0)?),
                name: row.get(1)?,
                active: millis(row.get(2)?),
                before_tracking: millis(row.get(3)?),
                last_session: last
                    .map(|(at, offset)| {
                        Ok::<_, rusqlite::Error>(LastSession {
                            at: timestamp(at, 4)?,
                            wall: wall_time(at + offset * 60_000, 4)?,
                        })
                    })
                    .transpose()?,
                absorbed: Vec::new(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Les jeux fusionnés, par jeu où ils l'ont été, dans l'ordre de leur
    /// création ; ceux du seul jeu `into` s'il est donné (la fiche).
    pub(crate) fn absorbed_games(
        &self,
        into: Option<GameId>,
    ) -> Result<HashMap<GameId, Vec<AbsorbedGame>>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.merged_into, t.id, {GAME_NAME}
             FROM game t
             LEFT JOIN game_metadata md ON md.game_id = t.id
             WHERE t.merged_into IS NOT NULL AND NOT {ERASING}
               AND (?1 IS NULL OR t.merged_into = ?1)
             ORDER BY t.id",
            ERASING = awaits_erasure!("t")
        ))?;
        let mut games: HashMap<GameId, Vec<AbsorbedGame>> = HashMap::new();
        let rows = statement.query_map([into.map(|id| id.0)], |row| {
            Ok((
                GameId(row.get(0)?),
                AbsorbedGame {
                    id: GameId(row.get(1)?),
                    name: row.get(2)?,
                },
            ))
        })?;
        for row in rows {
            let (target, game) = row?;
            games.entry(target).or_default().push(game);
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests;
