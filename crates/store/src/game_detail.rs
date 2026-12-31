//! La fiche d'un jeu (T053, FR-011) : son temps, ses sessions et son temps
//! d'avant le suivi.
//!
//! Mêmes règles que l'accueil et l'onglet Jeux : un jeu reprend les sessions
//! des jeux fusionnés dans le sien, une session compte en entier le jour où
//! elle commence (FR-054), et rien de ce qui est en cours d'effacement n'est
//! compté. Le temps importé des launchers reste à part : il n'entre ni dans
//! le temps de jeu, ni dans la moyenne, ni dans la série (FR-011, FR-032).

use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use rusqlite::OptionalExtension;
use tdj_core::model::{GameId, Launcher, SessionId};

use crate::counted::{COUNTED_FROM, GAME_NAME, OF_GAME, awaits_erasure, game_programs};
use crate::friends::{GameFriend, SessionFriends};
use crate::library::AbsorbedGame;
use crate::stats::{DayTotal, date_column, millis, timestamp, wall_time};
use crate::{ReadStore, Result};

/// Tout ce que la fiche d'un jeu montre, d'un seul instantané de la base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameDetail {
    pub id: GameId,
    pub name: String,
    /// Les launchers qui le connaissent, le sien et ceux des jeux fusionnés
    /// dans le sien, dans l'ordre de [`Launcher::ALL`].
    pub launchers: Vec<Launcher>,
    /// Temps actif de ses sessions comptées.
    pub active: Duration,
    /// Temps pendant lequel il est resté ouvert, pauses comprises (« Jeu
    /// ouvert »).
    pub launched: Duration,
    /// Temps importé de chaque launcher, à part (FR-032).
    pub before_tracking: Vec<PriorTime>,
    /// Temps actif de chaque jour joué, du plus ancien au plus récent. Un
    /// jour sans session n'a pas de ligne.
    pub days: Vec<DayTotal>,
    /// Ses sessions, de la plus récente à la plus ancienne.
    pub sessions: Vec<GameSession>,
    /// Les amis vus dans ses sessions, ceux avec qui on y a le plus joué
    /// d'abord.
    pub friends: Vec<GameFriend>,
    /// Les jeux fusionnés dans le sien, qu'on peut en séparer (FR-025).
    pub absorbed: Vec<AbsorbedGame>,
    /// Il a au moins un programme suivi : « Ce n'est pas un jeu » a de quoi
    /// écarter. Un jeu connu de son seul launcher n'en a pas ; c'est
    /// « Supprimer le jeu » qui s'applique.
    pub has_programs: bool,
}

/// Temps compté par un launcher avant le début du suivi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriorTime {
    pub launcher: Launcher,
    pub total: Duration,
}

/// Une session de la fiche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameSession {
    pub id: SessionId,
    /// L'instant où elle a commencé : l'ordre des sessions, même jouées sous
    /// deux fuseaux.
    pub started_at: Timestamp,
    /// Heures murales de début et de fin, à l'heure locale de la session.
    pub started: DateTime,
    pub ended: DateTime,
    pub active: Duration,
    pub launched: Duration,
    /// Encore en cours : sa fin et ses durées sont celles du dernier point
    /// de contrôle.
    pub is_open: bool,
    /// `None` : aucun à nommer.
    pub friends: Option<SessionFriends>,
}

impl GameDetail {
    /// La première session, la plus ancienne.
    pub fn first_session(&self) -> Option<&GameSession> {
        self.sessions.last()
    }

    /// La dernière session, la plus récente.
    pub fn last_session(&self) -> Option<&GameSession> {
        self.sessions.first()
    }
}

impl ReadStore {
    /// La fiche du jeu `id`, dans une seule transaction de lecture. `None`
    /// si le jeu n'existe pas, est en cours d'effacement, ou a été fusionné
    /// dans un autre (sa fiche est alors celle de cet autre jeu).
    pub fn game_detail(&self, id: GameId) -> Result<Option<GameDetail>> {
        let snapshot = self.conn.unchecked_transaction()?;
        let Some(name) = self.detail_name(id)? else {
            return Ok(None);
        };
        let mut sessions = self.detail_sessions(id)?;
        let seen = self.friends_seen(sessions.iter().map(|s| s.id))?;
        let mut named = seen.by_session(sessions.iter().map(|s| (s.id, s.active)));
        for session in &mut sessions {
            session.friends = named.remove(&session.id);
        }
        let detail = GameDetail {
            id,
            name,
            launchers: self.detail_launchers(id)?,
            active: sessions.iter().map(|s| s.active).sum(),
            launched: sessions.iter().map(|s| s.launched).sum(),
            before_tracking: self.detail_prior_time(id)?,
            days: self.detail_days(id)?,
            sessions,
            friends: seen.totals(),
            absorbed: self
                .absorbed_games(Some(id))?
                .remove(&id)
                .unwrap_or_default(),
            has_programs: self.conn.query_row(
                concat!("SELECT EXISTS (SELECT 1 ", game_programs!(), ")"),
                [id.0],
                |row| row.get(0),
            )?,
        };
        snapshot.commit()?;
        Ok(Some(detail))
    }

    fn detail_name(&self, id: GameId) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {GAME_NAME} FROM game t
                     LEFT JOIN game_metadata md ON md.game_id = t.id
                     WHERE t.id = ?1 AND t.merged_into IS NULL AND NOT {ERASING}",
                    ERASING = awaits_erasure!("t")
                ),
                [id.0],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn detail_sessions(&self, id: GameId) -> Result<Vec<GameSession>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.id, s.started_at, s.ended_at, s.utc_offset_min, s.active_ms,
                    s.launched_ms, s.is_open
             {COUNTED_FROM} {OF_GAME}
             ORDER BY s.started_at DESC, s.id DESC"
        ))?;
        let rows = statement.query_map([id.0], |row| {
            let started_at: i64 = row.get(1)?;
            let ended_at: i64 = row.get(2)?;
            let offset_ms = row.get::<_, i64>(3)? * 60_000;
            Ok(GameSession {
                id: SessionId(row.get(0)?),
                started_at: timestamp(started_at, 1)?,
                started: wall_time(started_at + offset_ms, 1)?,
                ended: wall_time(ended_at + offset_ms, 2)?,
                active: millis(row.get(4)?),
                launched: millis(row.get(5)?),
                is_open: row.get(6)?,
                // `game_detail` les ajoute : il en tire aussi les totaux.
                friends: None,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn detail_days(&self, id: GameId) -> Result<Vec<DayTotal>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.local_date, SUM(s.active_ms) {COUNTED_FROM} {OF_GAME}
             GROUP BY s.local_date ORDER BY s.local_date"
        ))?;
        let rows = statement.query_map([id.0], |row| {
            Ok(DayTotal {
                date: date_column(row, 0)?,
                active: millis(row.get(1)?),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn detail_launchers(&self, id: GameId) -> Result<Vec<Launcher>> {
        let mut statement = self.conn.prepare(
            "SELECT DISTINCT s.launcher
             FROM game_source s JOIN game g ON g.id = s.game_id
             WHERE COALESCE(g.merged_into, g.id) = ?1 AND g.purge_after IS NULL",
        )?;
        let rows = statement.query_map([id.0], |row| row.get::<_, String>(0))?;
        let mut launchers = Vec::new();
        for row in rows {
            // Catalogue, émulateur ou ajout à la main : pas un launcher.
            launchers.extend(Launcher::parse(&row?));
        }
        launchers.sort_by_key(|l| launcher_rank(*l));
        Ok(launchers)
    }

    /// Le temps importé du jeu et des jeux fusionnés dans le sien, par
    /// launcher, dans l'ordre de [`Launcher::ALL`] comme `launchers`. Un
    /// launcher inconnu de cette version est laissé de côté, comme dans
    /// `detail_launchers` : la fiche s'affiche quand même.
    fn detail_prior_time(&self, id: GameId) -> Result<Vec<PriorTime>> {
        let mut statement = self.conn.prepare(
            "SELECT p.launcher, SUM(p.total_ms)
             FROM prior_time p JOIN game g ON g.id = p.game_id
             WHERE COALESCE(g.merged_into, g.id) = ?1 AND g.purge_after IS NULL
             GROUP BY p.launcher",
        )?;
        let rows = statement.query_map([id.0], |row| {
            Ok((row.get::<_, String>(0)?, millis(row.get(1)?)))
        })?;
        let mut prior = Vec::new();
        for row in rows {
            let (launcher, total) = row?;
            if let Some(launcher) = Launcher::parse(&launcher) {
                prior.push(PriorTime { launcher, total });
            }
        }
        prior.sort_by_key(|p| launcher_rank(p.launcher));
        Ok(prior)
    }
}

fn launcher_rank(launcher: Launcher) -> Option<usize> {
    Launcher::ALL.iter().position(|l| *l == launcher)
}

#[cfg(test)]
mod tests;
