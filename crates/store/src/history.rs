//! Ce que l'onglet Historique lit (T058, FR-012) : le temps de chaque jour
//! d'une semaine ou d'un mois, de chaque mois d'une année, les jeux les plus
//! joués de la période et les sessions d'un jour.
//!
//! Comme pour l'accueil ([`crate::WeekStats`]), une session compte en entier
//! le jour local où elle a commencé (FR-054), dans le jeu où son jeu
//! d'origine a été fusionné. La comparaison à la période précédente viendra
//! avec L21.

use std::time::Duration;

use jiff::civil::{Date, DateTime};
use jiff::{Timestamp, ToSpan};
use tdj_core::model::{GameId, SessionId};

use crate::counted::{COUNTED_FROM, GAME_NAME};
use crate::stats::{DayTotal, GameTotal, millis, timestamp, wall_time};
use crate::{ReadStore, Result};

/// Une période de l'Historique, d'un seul instantané de la base : le total,
/// les jours et la liste des jeux se recoupent (DESIGN.md, règle 16).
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
    /// Les jeux joués sur la période, du plus joué au moins joué.
    pub games: Vec<GameTotal>,
}

impl HistoryPeriod {
    pub fn total(&self) -> Duration {
        self.days.iter().map(|d| d.active).sum()
    }

    /// Le temps de chaque mois de la période où il y en a eu, du plus
    /// ancien au plus récent, sous le premier jour du mois : les douze
    /// barres de la vue Année.
    pub fn months(&self) -> Vec<DayTotal> {
        let mut months: Vec<DayTotal> = Vec::new();
        for day in &self.days {
            let month = day.date.first_of_month();
            match months.last_mut() {
                Some(last) if last.date == month => last.active += day.active,
                _ => months.push(DayTotal {
                    date: month,
                    active: day.active,
                }),
            }
        }
        months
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
    /// La période de `first` à `last` inclus (dates locales) : une semaine,
    /// un mois ou une année.
    pub fn history_period(&self, first: Date, last: Date) -> Result<HistoryPeriod> {
        let snapshot = self.conn.unchecked_transaction()?;
        let period = HistoryPeriod {
            first,
            last,
            tracking_start: self.tracking_start()?,
            days: self.daily_totals(first, last)?,
            games: self.game_totals(first, last)?,
        };
        snapshot.commit()?;
        Ok(period)
    }

    /// L'année civile de `day`, du 1er janvier au 31 décembre.
    pub fn history_year(&self, day: Date) -> Result<HistoryPeriod> {
        let first = day.first_of_year();
        self.history_period(first, first + 1.year() - 1.day())
    }

    /// Le mois de `day`, du 1er au dernier jour.
    pub fn history_month(&self, day: Date) -> Result<HistoryPeriod> {
        self.history_period(day.first_of_month(), day.last_of_month())
    }

    /// Les sessions du jour `date` (la date locale où elles ont commencé),
    /// dans l'ordre où elles ont commencé.
    pub fn day_sessions(&self, date: Date) -> Result<Vec<DaySession>> {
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
