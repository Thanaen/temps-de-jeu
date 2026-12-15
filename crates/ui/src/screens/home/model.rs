//! Ce que l'accueil affiche, calculé avant le dessin.
//!
//! Deux sources : les agrégats de la base ([`WeekStats`], relus à
//! `data_changed`) et l'état en direct de l'agent ([`LiveNow`]). Entre deux
//! écritures de l'agent (toutes les minutes), la base retarde sur la session
//! en cours : l'avance du direct sur la base est ajoutée au jour, à la
//! semaine, au jeu en cours et à la barre d'aujourd'hui, pour que les totaux
//! se recoupent (DESIGN.md, règle 16). Une session compte pour le jour où elle
//! a commencé (FR-054) : une session de la veille n'avance pas aujourd'hui, et
//! un message de la veille n'est pas le total d'aujourd'hui.

use std::time::Duration;

use jiff::civil::Date;
use tdj_core::protocol::CurrentSession;
use tdj_core::stats::Gap;
use tdj_store::{GameTotal, WeekStats};

use crate::chart::ChartDay;
use crate::feed::LiveNow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeView {
    pub first_launch: bool,
    pub today: Duration,
    pub week: Duration,
    pub days: Vec<ChartDay>,
    pub today_games: Vec<GameTotal>,
    pub week_games: Vec<GameTotal>,
    /// L'écart avec la semaine d'avant, à ce stade.
    pub compare: Option<Gap>,
}

/// Ce que la session en cours ajoute à ce que la base sait.
struct Ahead<'a> {
    current: &'a CurrentSession,
    by: Duration,
}

impl Ahead<'_> {
    /// Les jeux avec le temps de la session en cours en plus, reclassés.
    fn credit(ahead: Option<&Ahead<'_>>, games: &[GameTotal]) -> Vec<GameTotal> {
        let mut games = games.to_vec();
        if let Some(Ahead { current, by }) = ahead.filter(|a| !a.by.is_zero()) {
            match games.iter_mut().find(|g| g.id == current.game_id) {
                Some(game) => game.active += *by,
                None => games.push(GameTotal {
                    id: current.game_id,
                    name: current.name.clone(),
                    active: *by,
                }),
            }
            GameTotal::rank(&mut games);
        }
        games
    }
}

fn day_total(stats: &WeekStats, date: Date) -> Duration {
    stats
        .days
        .iter()
        .find(|d| d.date == date)
        .map_or(Duration::ZERO, |d| d.active)
}

impl HomeView {
    pub fn compose(stats: &WeekStats, live: Option<&LiveNow>) -> HomeView {
        let today = stats.today;
        let store_today = day_total(stats, today);
        // Le direct n'ajoute rien hors d'une session, ni d'un message d'un
        // autre jour que celui des stats, ni d'une session d'un autre jour.
        let ahead = live.and_then(|live| {
            let current = live.current.as_ref()?;
            let counted = live.on == Some(today) && live.session_started_on == Some(today);
            counted.then(|| Ahead {
                current,
                by: Duration::from_millis(live.today_active_ms.max(0) as u64)
                    .saturating_sub(store_today),
            })
        });
        let by = ahead.as_ref().map_or(Duration::ZERO, |a| a.by);
        let week_store: Duration = stats.week_games.iter().map(|g| g.active).sum();
        let week = week_store + by;
        let today_games = Ahead::credit(ahead.as_ref(), &stats.today_games);
        let days = stats
            .week
            .days()
            .into_iter()
            .map(|date| {
                let is_today = date == today;
                // Ni à venir, ni d'avant le début du suivi : ni zéro, ni barre.
                let measured = date <= today
                    && stats
                        .tracking_start
                        .is_some_and(|start| start.date() <= date);
                // Aujourd'hui est mesuré, même à zéro : l'accueil le montre dès
                // le premier lancement.
                let active = if is_today {
                    Some(store_today + by)
                } else {
                    measured.then(|| day_total(stats, date))
                };
                // Les jeux du jour : ceux de la base, et la session en cours
                // aujourd'hui.
                let games = if is_today {
                    today_games.iter().map(|g| (g.id, g.active)).collect()
                } else {
                    stats
                        .day_games
                        .iter()
                        .filter(|g| g.date == date)
                        .map(|g| (g.id, g.active))
                        .collect()
                };
                ChartDay {
                    date,
                    active,
                    today: is_today,
                    games,
                }
            })
            .collect();
        HomeView {
            first_launch: stats.tracking_start.is_none() && by.is_zero(),
            today: store_today + by,
            week,
            days,
            today_games,
            week_games: Ahead::credit(ahead.as_ref(), &stats.week_games),
            compare: stats.previous.and_then(|previous| previous.gap(week)),
        }
    }
}
