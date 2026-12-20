//! Ce que l'onglet Historique lit (T058, FR-012) : le temps de chaque jour
//! d'une semaine ou d'un mois, de chaque mois d'une année, les jeux les plus
//! joués de la période et les sessions d'un jour.
//!
//! Comme pour l'accueil ([`crate::WeekStats`]), une session compte en entier
//! le jour local où elle a commencé (FR-054), dans le jeu où son jeu
//! d'origine a été fusionné. Le temps de la période d'avant, arrêté au même
//! jour et à la même heure pour la période en cours, vient avec (L21).

use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use tdj_core::model::{GameId, SessionId};
use tdj_core::stats::{Period, Previous};

use crate::counted::{COUNTED_FROM, GAME_NAME};
use crate::stats::{DayTotal, GameTotal, date_column, millis, timestamp, wall_time};
use crate::{ReadStore, Result};

/// Ce que la colonne de droite montre à côté de la période.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryDetail {
    /// Les sessions de ce jour : vues Semaine et Mois.
    Day(Date),
    /// Les jeux les plus joués de la période : vue Année.
    Games,
}

/// Une période de l'Historique, d'un seul instantané de la base : le total,
/// les jours, la liste des jeux et les sessions du jour se recoupent
/// (DESIGN.md, règle 16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryPeriod {
    pub first: Date,
    pub last: Date,
    /// Début du suivi : les jours d'avant ne sont pas « rien joué » mais
    /// « pas encore suivi ». `None` tant qu'aucune session n'a été mesurée.
    pub tracking_start: Option<DateTime>,
    /// Les jours avec du temps de jeu, du plus ancien au plus récent ; un
    /// jour sans session n'a pas de ligne.
    pub days: Vec<DayTotal>,
    /// Avec [`HistoryDetail::Games`] : les jeux joués sur la période, du
    /// plus joué au moins joué. Vide sinon.
    pub games: Vec<GameTotal>,
    /// Avec [`HistoryDetail::Day`] : les sessions de ce jour. Vide sinon.
    pub sessions: Vec<DaySession>,
    /// Le temps de la période d'avant, arrêté au même jour et à la même
    /// heure si la période est en cours ; `None` si elle n'a pas été suivie
    /// dès son premier jour ([`Period::baseline`]).
    pub previous: Option<Previous>,
    /// Les sessions encore ouvertes qui comptent dans la période, quel que
    /// soit le jour choisi.
    pub open: Vec<OpenSession>,
}

/// Une session encore ouverte, telle qu'au dernier point de contrôle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSession {
    /// Ce qui la désigne dans l'état en direct de l'agent.
    pub started_at: Timestamp,
    /// Le jeu affiché sous lequel elle compte.
    pub game: GameId,
    pub name: String,
    /// Le jour où elle compte (FR-054).
    pub date: Date,
    pub active: Duration,
}

impl HistoryPeriod {
    /// Rien de lu : la base est absente ou illisible.
    pub fn empty(first: Date, last: Date) -> HistoryPeriod {
        HistoryPeriod {
            first,
            last,
            tracking_start: None,
            days: Vec::new(),
            games: Vec::new(),
            sessions: Vec::new(),
            previous: None,
            open: Vec::new(),
        }
    }

    pub fn total(&self) -> Duration {
        self.days.iter().map(|d| d.active).sum()
    }
}

/// Une session de la liste d'un jour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaySession {
    pub id: SessionId,
    /// Le jeu pour les stats (la cible d'une fusion, s'il y en a une).
    pub game: GameId,
    pub name: String,
    /// L'instant où elle a commencé : ce qui la désigne dans l'état en direct
    /// de l'agent.
    pub started_at: Timestamp,
    /// Heures murales de début et de fin, à l'heure locale de la session.
    pub started: DateTime,
    pub ended: DateTime,
    pub active: Duration,
    /// Encore en cours : sa fin et son temps sont ceux du dernier point de
    /// contrôle.
    pub is_open: bool,
}

impl ReadStore {
    /// La période `period`, vue à `now` (heure murale locale), avec ce que
    /// `detail` demande.
    pub fn history_period(
        &self,
        period: Period,
        now: DateTime,
        detail: HistoryDetail,
    ) -> Result<HistoryPeriod> {
        let Period { first, last, .. } = period;
        let snapshot = self.conn.unchecked_transaction()?;
        let tracking_start = self.tracking_start()?;
        let previous = self.previous(period, now, tracking_start)?;
        let (games, sessions) = match detail {
            HistoryDetail::Games => (self.game_totals(first, last)?, Vec::new()),
            HistoryDetail::Day(day) => (Vec::new(), self.day_sessions(day)?),
        };
        let period = HistoryPeriod {
            first,
            last,
            tracking_start,
            days: self.daily_totals(first, last)?,
            games,
            sessions,
            previous,
            open: self.open_sessions(first, last)?,
        };
        snapshot.commit()?;
        Ok(period)
    }

    /// Les sessions encore ouvertes qui comptent de `first` à `last`.
    pub(crate) fn open_sessions(&self, first: Date, last: Date) -> Result<Vec<OpenSession>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.started_at, t.id, {GAME_NAME}, s.local_date, s.active_ms
             {COUNTED_FROM}
               AND s.is_open = 1 AND s.local_date BETWEEN ?1 AND ?2"
        ))?;
        let rows = statement.query_map([first.to_string(), last.to_string()], |row| {
            Ok(OpenSession {
                started_at: timestamp(row.get(0)?, 0)?,
                game: GameId(row.get(1)?),
                name: row.get(2)?,
                date: date_column(row, 3)?,
                active: millis(row.get(4)?),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Les sessions du jour `date` (la date locale où elles ont commencé),
    /// dans l'ordre où elles ont commencé.
    fn day_sessions(&self, date: Date) -> Result<Vec<DaySession>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.id, t.id, {GAME_NAME}, s.started_at, s.ended_at, s.utc_offset_min,
                    s.active_ms, s.is_open
             {COUNTED_FROM} AND s.local_date = ?1
             ORDER BY s.started_at, s.id"
        ))?;
        let rows = statement.query_map([date.to_string()], |row| {
            let offset_ms = row.get::<_, i64>(5)? * 60_000;
            let started_at: i64 = row.get(3)?;
            Ok(DaySession {
                id: SessionId(row.get(0)?),
                game: GameId(row.get(1)?),
                name: row.get(2)?,
                started_at: timestamp(started_at, 3)?,
                started: wall_time(started_at + offset_ms, 3)?,
                ended: wall_time(row.get::<_, i64>(4)? + offset_ms, 4)?,
                active: millis(row.get(6)?),
                is_open: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests;
