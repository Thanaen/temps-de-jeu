//! Les amis vus dans les parties (specs/002-amis-de-jeu) : l'agent ajoute
//! chaque relevé à la session en cours, l'interface lit les noms d'une
//! session et les totaux d'un jeu.
//!
//! Tout est rattaché à la session : supprimée, elle emporte ses amis, et un
//! ami que plus aucune session ne cite est oublié.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::Duration;

use rusqlite::{Connection, params};
use tdj_core::friends::{Reading, Tie};
use tdj_core::model::{GameId, SessionId};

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

/// Les amis qu'une session nomme : ceux vus dans la partie, sinon ceux
/// restés sur le jeu pendant au moins la moitié du temps actif. Bien des
/// jeux ne disent jamais où sont leurs joueurs (research.md, R2) : sans ces
/// derniers, une soirée jouée ensemble se lirait comme jouée seul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionFriends {
    /// Le même pour tous.
    pub tie: Tie,
    /// Du plus présent au moins présent, jamais vide.
    pub names: Vec<String>,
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

/// Les amis vus dans des sessions déjà lues, avec leurs temps.
pub(crate) struct Seen(Vec<SeenRow>);

/// Une ligne de `session_friend`, avec le nom de l'ami.
struct SeenRow {
    session: SessionId,
    friend: i64,
    name: String,
    together_ms: i64,
    possible_ms: i64,
}

impl ReadStore {
    /// Les amis vus dans `sessions`, en une requête sur leurs identifiants.
    /// La fiche et l'Historique viennent de lire ces sessions : les
    /// retrouver par une sous-requête coûtait plus que les amis eux-mêmes,
    /// même sans aucun ami (docs/perf/amis.md).
    pub(crate) fn friends_seen(
        &self,
        sessions: impl IntoIterator<Item = SessionId>,
    ) -> Result<Seen> {
        // Des `i64` : rien à échapper.
        let ids = sessions
            .into_iter()
            .map(|session| session.0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        if ids.is_empty() {
            return Ok(Seen(Vec::new()));
        }
        let mut statement = self.conn.prepare(&format!(
            "SELECT sf.session_id, f.id, f.name, sf.together_ms, sf.possible_ms
             FROM session_friend sf JOIN friend f ON f.id = sf.friend_id
             WHERE sf.session_id IN ({ids})"
        ))?;
        let rows = statement.query_map([], |row| {
            Ok(SeenRow {
                session: SessionId(row.get(0)?),
                friend: row.get(1)?,
                name: row.get(2)?,
                together_ms: row.get(3)?,
                possible_ms: row.get(4)?,
            })
        })?;
        Ok(Seen(rows.collect::<std::result::Result<_, _>>()?))
    }
}

impl Seen {
    /// Les amis que nomme chacune des `sessions`, données avec leur temps
    /// actif. Une session où un ami a été vu dans la partie ne nomme pas
    /// ceux qui n'étaient que sur le jeu.
    pub(crate) fn by_session(
        &self,
        sessions: impl IntoIterator<Item = (SessionId, Duration)>,
    ) -> HashMap<SessionId, SessionFriends> {
        if self.0.is_empty() {
            return HashMap::new();
        }
        let active: HashMap<SessionId, Duration> = sessions.into_iter().collect();
        let stayed = |r: &SeenRow| {
            r.possible_ms > 0
                && active
                    .get(&r.session)
                    .is_some_and(|active| millis(r.possible_ms) * 2 >= *active)
        };
        let mut named: Vec<(&SeenRow, Tie, i64)> = self
            .0
            .iter()
            .filter_map(|r| match r.together_ms {
                1.. => Some((r, Tie::Together, r.together_ms)),
                _ if stayed(r) => Some((r, Tie::Possible, r.possible_ms)),
                _ => None,
            })
            .collect();
        // Les amis certains d'abord : le premier fixe le lien de la session.
        named.sort_by_key(|(r, tie, ms)| {
            let possible = *tie == Tie::Possible;
            (possible, Reverse(*ms), r.name.as_str(), r.friend)
        });
        let mut friends: HashMap<SessionId, SessionFriends> = HashMap::new();
        for (row, tie, _) in named {
            let session = friends.entry(row.session).or_insert(SessionFriends {
                tie,
                names: Vec::new(),
            });
            if session.tie == tie {
                session.names.push(row.name.clone());
            }
        }
        friends
    }

    /// Les amis vus sur toutes ces sessions, ceux avec qui on a le plus joué
    /// d'abord.
    pub(crate) fn totals(&self) -> Vec<GameFriend> {
        let mut totals: HashMap<i64, GameFriend> = HashMap::new();
        for row in &self.0 {
            let total = totals.entry(row.friend).or_insert_with(|| GameFriend {
                name: row.name.clone(),
                sessions: 0,
                together: Duration::ZERO,
                possible: Duration::ZERO,
            });
            total.sessions += u32::from(row.together_ms > 0);
            total.together += millis(row.together_ms);
            total.possible += millis(row.possible_ms);
        }
        let mut totals: Vec<(i64, GameFriend)> = totals
            .into_iter()
            .filter(|(_, t)| !(t.together + t.possible).is_zero())
            .collect();
        totals.sort_by(|(a_id, a), (b_id, b)| {
            (Reverse(a.together), Reverse(a.possible), &a.name, a_id).cmp(&(
                Reverse(b.together),
                Reverse(b.possible),
                &b.name,
                b_id,
            ))
        });
        totals.into_iter().map(|(_, total)| total).collect()
    }
}

#[cfg(test)]
mod tests;
