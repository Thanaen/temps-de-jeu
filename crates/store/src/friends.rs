//! Les amis vus dans les parties (specs/002-amis-de-jeu) : l'agent ajoute
//! chaque relevé à la session en cours, l'interface lit les noms d'une
//! session et les totaux d'un jeu.
//!
//! Tout est rattaché à la session : supprimée, elle emporte ses amis, et un
//! ami que plus aucune session ne cite est oublié.

use std::collections::HashMap;
use std::time::Duration;

use rusqlite::{Connection, ToSql, params};
use tdj_core::friends::{Reading, Tie};
use tdj_core::model::{GameId, SessionId};

use crate::counted::{COUNTED_FROM, OF_GAME};
use crate::stats::millis;
use crate::{ReadStore, Result, Store};

/// Ce que Steam rend pour un nom qu'il n'a pas encore reçu.
const UNKNOWN_NAME: &str = "[unknown]";

/// Un ami, sur toutes les sessions d'un jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFriend {
    pub name: String,
    /// Sessions où il a été vu dans le même salon ou sur le même serveur.
    pub sessions: u32,
    pub together: Duration,
    /// Temps passé sur le jeu au même moment sans qu'on puisse trancher.
    pub possible: Duration,
}

impl Store {
    /// Les identifiants Steam du jeu `game` et de ceux fusionnés avec lui.
    pub fn steam_apps(&self, game: GameId) -> Result<Vec<u32>> {
        let mut statement = self.conn.prepare_cached(
            "SELECT s.external_id
             FROM game mine
             JOIN game g ON COALESCE(g.merged_into, g.id) = COALESCE(mine.merged_into, mine.id)
             JOIN game_source s ON s.game_id = g.id AND s.launcher = 'steam'
             WHERE mine.id = ?1",
        )?;
        let ids = statement.query_map([game.0], |row| row.get::<_, String>(0))?;
        let mut apps = Vec::new();
        for id in ids {
            // Un raccourci ajouté à la main n'a pas d'identifiant court.
            apps.extend(id?.parse::<u32>());
        }
        Ok(apps)
    }

    /// Ajoute `elapsed_ms`, le temps joué que `reading` représente, à la
    /// session et à chaque ami vu ; 0 dit seulement que Steam a été
    /// interrogé. Une session disparue entre-temps est ignorée.
    pub fn add_friends(
        &mut self,
        session: SessionId,
        reading: &Reading,
        elapsed_ms: i64,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        let placed_ms = if reading.placed { elapsed_ms } else { 0 };
        let updated = tx.execute(
            "UPDATE session SET placed_ms = COALESCE(placed_ms, 0) + ?2 WHERE id = ?1",
            params![session.0, placed_ms],
        )?;
        if updated == 0 {
            return Ok(());
        }
        let seen = if elapsed_ms > 0 {
            reading.friends.as_slice()
        } else {
            &[]
        };
        for friend in seen {
            // Un nom inconnu ne remplace pas celui qu'on avait.
            let name =
                Some(friend.name.trim()).filter(|name| !name.is_empty() && *name != UNKNOWN_NAME);
            let id: i64 = tx.query_row(
                "INSERT INTO friend (launcher, external_id, name)
                 VALUES ('steam', ?1, COALESCE(?2, ?1))
                 ON CONFLICT (launcher, external_id)
                 DO UPDATE SET name = COALESCE(?2, name)
                 RETURNING id",
                params![friend.external_id, name],
                |row| row.get(0),
            )?;
            let (together, possible) = match friend.tie {
                Tie::Together => (elapsed_ms, 0),
                Tie::Possible => (0, elapsed_ms),
            };
            tx.execute(
                "INSERT INTO session_friend (session_id, friend_id, together_ms, possible_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (session_id, friend_id) DO UPDATE SET
                     together_ms = together_ms + excluded.together_ms,
                     possible_ms = possible_ms + excluded.possible_ms",
                params![session.0, id, together, possible],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// Donne à la session `kept` les amis de `gone`, qui va être supprimée parce
/// qu'elle ne fait qu'une avec elle.
pub(crate) fn move_friends(conn: &Connection, gone: i64, kept: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO session_friend (session_id, friend_id, together_ms, possible_ms)
         SELECT ?2, friend_id, together_ms, possible_ms
         FROM session_friend WHERE session_id = ?1
         ON CONFLICT (session_id, friend_id) DO UPDATE SET
             together_ms = together_ms + excluded.together_ms,
             possible_ms = possible_ms + excluded.possible_ms",
        [gone, kept],
    )?;
    conn.execute(
        "UPDATE session SET placed_ms = COALESCE(session.placed_ms, 0) + gone.placed_ms
         FROM (SELECT placed_ms FROM session WHERE id = ?1) AS gone
         WHERE session.id = ?2 AND gone.placed_ms IS NOT NULL",
        [gone, kept],
    )?;
    Ok(())
}

/// Oublie les amis que plus aucune session ne cite.
pub(crate) fn forget_unseen(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM friend
         WHERE NOT EXISTS (SELECT 1 FROM session_friend WHERE friend_id = friend.id)",
        [],
    )
}

impl ReadStore {
    /// Les amis avec qui chaque session de `sessions` (une sous-requête
    /// d'identifiants) a été jouée, du plus présent au moins présent.
    pub(crate) fn friends_of(
        &self,
        sessions: &str,
        params: &[&dyn ToSql],
    ) -> Result<HashMap<SessionId, Vec<String>>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT sf.session_id, f.name
             FROM session_friend sf JOIN friend f ON f.id = sf.friend_id
             WHERE sf.together_ms > 0 AND sf.session_id IN ({sessions})
             ORDER BY sf.together_ms DESC, f.name, f.id"
        ))?;
        let rows = statement.query_map(params, |row| Ok((SessionId(row.get(0)?), row.get(1)?)))?;
        let mut friends: HashMap<SessionId, Vec<String>> = HashMap::new();
        for row in rows {
            let (session, name) = row?;
            friends.entry(session).or_default().push(name);
        }
        Ok(friends)
    }

    /// Les amis vus dans les sessions comptées du jeu, ceux avec qui on y a
    /// le plus joué d'abord.
    pub(crate) fn game_friends(&self, game: GameId) -> Result<Vec<GameFriend>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT f.name, SUM(sf.together_ms > 0), SUM(sf.together_ms), SUM(sf.possible_ms)
             FROM session_friend sf JOIN friend f ON f.id = sf.friend_id
             WHERE sf.session_id IN (SELECT s.id {COUNTED_FROM} {OF_GAME})
             GROUP BY f.id
             HAVING SUM(sf.together_ms) + SUM(sf.possible_ms) > 0
             ORDER BY SUM(sf.together_ms) DESC, SUM(sf.possible_ms) DESC, f.name, f.id"
        ))?;
        let rows = statement.query_map([game.0], |row| {
            Ok(GameFriend {
                name: row.get(0)?,
                sessions: row.get(1)?,
                together: millis(row.get(2)?),
                possible: millis(row.get(3)?),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests;
