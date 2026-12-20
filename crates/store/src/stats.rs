//! Agrégats que l'interface lit pour l'accueil (T043, FR-010) : temps actif
//! par jour, par jeu et par période.
//!
//! Le temps est celui de `session.active_ms`, rangé à la date locale où la
//! session a commencé (FR-054) : une session à cheval sur minuit compte en
//! entier ce jour-là. Le jeu d'une session est le jeu où son jeu d'origine a
//! été fusionné, s'il l'a été. La base écrit les dates en texte
//! (`AAAA-MM-JJ`) : elles sont lues et écrites ici, l'appelant ne voit que
//! des dates, des heures murales et des durées.

use std::cmp::Reverse;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use rusqlite::types::Type;
use rusqlite::{Row, params};
use tdj_core::format::search_key;
use tdj_core::model::GameId;
use tdj_core::platform::Weekday;
use tdj_core::stats::{Baseline, Period, Previous};
use tdj_core::week::Week;

use crate::counted::{COUNTED_FROM, GAME_NAME};
use crate::{ReadStore, Result};

/// Temps actif d'un jour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTotal {
    pub date: Date,
    pub active: Duration,
}

/// Temps actif d'un jeu un jour donné : un morceau de la barre de ce jour
/// sur l'accueil (#115).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayGame {
    pub date: Date,
    /// Le jeu pour les stats (la cible d'une fusion, s'il y en a une).
    pub id: GameId,
    pub active: Duration,
}

/// Temps actif d'un jeu sur une période.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameTotal {
    /// Le jeu pour les stats (la cible d'une fusion, s'il y en a une).
    pub id: GameId,
    pub name: String,
    pub active: Duration,
}

impl GameTotal {
    /// Du plus joué au moins joué, à égalité par nom sans casse ni accents,
    /// puis par identifiant : le classement des jeux de l'accueil, celui de
    /// la base et celui de l'écran qui y ajoute la session en cours. C'est
    /// aussi celui de l'onglet Jeux ([`crate::LibraryOrder::Time`]).
    pub fn rank(games: &mut [GameTotal]) {
        games.sort_by_cached_key(|game| (Reverse(game.active), search_key(&game.name), game.id.0));
    }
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

/// Tout ce que l'accueil lit, d'un seul instantané de la base : les totaux se
/// recoupent (DESIGN.md, règle 16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekStats {
    pub today: Date,
    pub week: Week,
    /// Début du suivi : l'heure murale du début de la première session
    /// comptée. `None` tant qu'aucune session n'a été mesurée.
    pub tracking_start: Option<DateTime>,
    /// Un jour sans session n'a pas de ligne.
    pub days: Vec<DayTotal>,
    /// Le temps de chaque jeu, jour par jour : ce qui fait chaque barre. Par
    /// jour, puis du plus joué au moins joué ; un jeu sans temps actif ce
    /// jour-là n'y est pas.
    pub day_games: Vec<DayGame>,
    pub today_games: Vec<GameTotal>,
    pub week_games: Vec<GameTotal>,
    /// Temps de la semaine d'avant, arrêté au même jour et à la même heure
    /// (FR-012) ; `None` si le suivi n'a pas commencé dès son premier jour.
    pub previous: Option<Previous>,
    /// Les sessions encore ouvertes, quel que soit leur jour : celle d'une
    /// partie commencée avant la semaine y est aussi.
    pub open: Vec<OpenSession>,
}

impl WeekStats {
    /// Ce qu'on affiche tant que la base n'a pas pu être lue : rien de mesuré.
    pub fn empty(now: DateTime, first_weekday: Weekday) -> WeekStats {
        WeekStats {
            today: now.date(),
            week: Week::containing(now.date(), first_weekday),
            tracking_start: None,
            days: Vec::new(),
            day_games: Vec::new(),
            today_games: Vec::new(),
            week_games: Vec::new(),
            previous: None,
            open: Vec::new(),
        }
    }
}

impl ReadStore {
    /// Les agrégats de la semaine de `now` (heure murale locale), dans une
    /// seule transaction de lecture : un instantané de la base, même si
    /// l'agent écrit entre deux requêtes.
    pub fn week_stats(&self, now: DateTime, first_weekday: Weekday) -> Result<WeekStats> {
        let snapshot = self.conn.unchecked_transaction()?;
        let today = now.date();
        let week = Week::containing(today, first_weekday);
        let tracking_start = self.tracking_start()?;
        let previous = self.previous(Period::week(week), now, tracking_start)?;
        let stats = WeekStats {
            today,
            week,
            tracking_start,
            days: self.daily_totals(week.first(), week.last())?,
            day_games: self.daily_game_totals(week.first(), week.last())?,
            today_games: self.game_totals(today, today)?,
            week_games: self.game_totals(week.first(), week.last())?,
            previous,
            open: self.open_sessions()?,
        };
        snapshot.commit()?;
        Ok(stats)
    }

    /// Les sessions encore ouvertes, quel que soit leur jour : le jour où
    /// la session en cours a commencé se lit ici, même avant la période
    /// affichée (une semaine qui commence pendant une partie).
    pub(crate) fn open_sessions(&self) -> Result<Vec<OpenSession>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.started_at, t.id, {GAME_NAME}, s.local_date, s.active_ms
             {COUNTED_FROM} AND s.is_open = 1
             ORDER BY s.started_at"
        ))?;
        let rows = statement.query_map([], |row| {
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

    /// Temps actif de chaque jour de `first` à `last` inclus où il y en a
    /// eu, du plus ancien au plus récent.
    pub(crate) fn daily_totals(&self, first: Date, last: Date) -> Result<Vec<DayTotal>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.local_date, SUM(s.active_ms) {COUNTED_FROM}
               AND s.local_date BETWEEN ?1 AND ?2
             GROUP BY s.local_date ORDER BY s.local_date"
        ))?;
        let rows = statement.query_map(params![first.to_string(), last.to_string()], |row| {
            Ok(DayTotal {
                date: date_column(row, 0)?,
                active: millis(row.get(1)?),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Temps actif de chaque jeu, chaque jour de `first` à `last` inclus :
    /// par jour, puis du plus joué au moins joué (à égalité, par
    /// identifiant).
    pub(crate) fn daily_game_totals(&self, first: Date, last: Date) -> Result<Vec<DayGame>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.local_date, t.id, SUM(s.active_ms) {COUNTED_FROM}
               AND s.local_date BETWEEN ?1 AND ?2
             GROUP BY s.local_date, t.id HAVING SUM(s.active_ms) > 0
             ORDER BY s.local_date, SUM(s.active_ms) DESC, t.id"
        ))?;
        let rows = statement.query_map(params![first.to_string(), last.to_string()], |row| {
            Ok(DayGame {
                date: date_column(row, 0)?,
                id: GameId(row.get(1)?),
                active: millis(row.get(2)?),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Temps actif de chaque jeu joué de `first` à `last` inclus, du plus
    /// joué au moins joué. Un jeu sans temps actif n'y est pas.
    pub(crate) fn game_totals(&self, first: Date, last: Date) -> Result<Vec<GameTotal>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.id, {GAME_NAME}, SUM(s.active_ms) {COUNTED_FROM}
               AND s.local_date BETWEEN ?1 AND ?2
             GROUP BY t.id HAVING SUM(s.active_ms) > 0"
        ))?;
        let rows = statement.query_map(params![first.to_string(), last.to_string()], |row| {
            Ok(GameTotal {
                id: GameId(row.get(0)?),
                name: row.get(1)?,
                active: millis(row.get(2)?),
            })
        })?;
        let mut games: Vec<GameTotal> = rows.collect::<std::result::Result<_, _>>()?;
        GameTotal::rank(&mut games);
        Ok(games)
    }

    /// Le temps de la période d'avant `period`, vue à `now`
    /// ([`Period::baseline`]).
    pub(crate) fn previous(
        &self,
        period: Period,
        now: DateTime,
        tracking_start: Option<DateTime>,
    ) -> Result<Option<Previous>> {
        period
            .baseline(now, tracking_start)
            .map(|baseline| {
                Ok(Previous {
                    baseline,
                    total: self.baseline_total(baseline)?,
                })
            })
            .transpose()
    }

    /// Temps actif de la période de `baseline`, jusqu'à son instant de
    /// coupure s'il y en a un (heure murale locale) : une session commencée
    /// après n'est pas comptée, et une session en cours à cet instant n'est
    /// comptée que jusqu'à lui, son temps actif étant réparti linéairement
    /// sur sa durée (FR-012, data-model.md).
    pub(crate) fn baseline_total(&self, baseline: Baseline) -> Result<Duration> {
        let until = baseline.until.map_or(i64::MAX, wall_ms);
        let total: i64 = self.conn.query_row(
            &format!(
                "SELECT COALESCE(SUM(CASE
                     WHEN ?3 >= s.ended_at + s.utc_offset_min * 60000 THEN s.active_ms
                     WHEN ?3 <= s.started_at + s.utc_offset_min * 60000 THEN 0
                     ELSE s.active_ms * (?3 - (s.started_at + s.utc_offset_min * 60000))
                          / (s.ended_at - s.started_at)
                   END), 0)
                 {COUNTED_FROM} AND s.local_date BETWEEN ?1 AND ?2"
            ),
            params![
                baseline.period.first.to_string(),
                baseline.period.last.to_string(),
                until
            ],
            |row| row.get(0),
        )?;
        Ok(millis(total))
    }

    /// Le début du suivi : l'heure murale du début de la première session
    /// comptée. Elle tombe le jour local le plus ancien, puisque `local_date`
    /// est la date murale du début d'une session (FR-054) : ce jour se trouve
    /// par l'index des dates (la sous-requête reprend les mêmes alias), et le
    /// minimum ne lit que ses sessions, au lieu de tout l'historique à chaque
    /// ouverture de l'accueil (docs/perf/agregats.md).
    pub(crate) fn tracking_start(&self) -> Result<Option<DateTime>> {
        let first: Option<i64> = self.conn.query_row(
            &format!(
                "SELECT MIN(s.started_at + s.utc_offset_min * 60000) {COUNTED_FROM}
                   AND s.local_date = (SELECT s.local_date {COUNTED_FROM}
                                       ORDER BY s.local_date LIMIT 1)"
            ),
            [],
            |row| row.get(0),
        )?;
        Ok(first.map(|ms| wall_time(ms, 0)).transpose()?)
    }
}

/// Un instant écrit en millisecondes dans la colonne `column`.
pub(crate) fn timestamp(ms: i64, column: usize) -> rusqlite::Result<Timestamp> {
    Timestamp::from_millisecond(ms).map_err(|e| conversion(column, Type::Integer, e))
}

/// Une heure murale telle que la base l'écrit (`started_at +
/// utc_offset_min`, comme si le décalage local était UTC), lue dans la
/// colonne `column`.
pub(crate) fn wall_time(ms: i64, column: usize) -> rusqlite::Result<DateTime> {
    timestamp(ms, column).map(|at| TimeZone::UTC.to_datetime(at))
}

pub(crate) fn millis(ms: i64) -> Duration {
    Duration::from_millis(u64::try_from(ms).unwrap_or(0))
}

/// L'heure murale comme la base la compare : `started_at + utc_offset_min`,
/// des millisecondes depuis l'époque, comme si le décalage local était UTC.
fn wall_ms(wall: DateTime) -> i64 {
    TimeZone::UTC
        .to_timestamp(wall)
        .expect("UTC n'a pas de transition : toute heure murale y existe")
        .as_millisecond()
}

pub(crate) fn date_column(row: &Row<'_>, index: usize) -> rusqlite::Result<Date> {
    let text: String = row.get(index)?;
    text.parse().map_err(|e| conversion(index, Type::Text, e))
}

fn conversion(
    index: usize,
    kind: Type,
    error: impl std::error::Error + Send + Sync + 'static,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, kind, Box::new(error))
}

#[cfg(test)]
mod tests;
