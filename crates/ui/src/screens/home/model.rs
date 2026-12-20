//! Ce que l'accueil affiche, calculé avant le dessin.
//!
//! Deux sources : les agrégats de la base ([`WeekStats`], relus à
//! `data_changed`) et l'état en direct de l'agent ([`LiveNow`]). Entre deux
//! écritures de l'agent (toutes les minutes), la base retarde sur les
//! sessions ouvertes : l'avance du direct ([`Ahead`]) est ajoutée aux jours,
//! à la semaine, aux barres et aux jeux, pour que les totaux se recoupent
//! (DESIGN.md, règle 16). Une session compte pour le jour où elle a commencé
//! (FR-054) : passé minuit, celle d'hier soir fait avancer hier, pas
//! aujourd'hui.

use std::time::Duration;

use jiff::civil::Date;
use tdj_core::stats::Gap;
use tdj_store::{GameTotal, WeekStats};

use crate::ahead::Ahead;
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
        let week_days = (stats.week.first(), stats.week.last());
        let aheads = Ahead::of(&stats.open, store_today, live, today, week_days);
        let by = Ahead::within(&aheads, week_days.0, week_days.1);
        let week_store: Duration = stats.week_games.iter().map(|g| g.active).sum();
        let week = week_store + by;
        let on = |date: Date| aheads.iter().filter(move |a| a.day == date);
        let played_today = store_today + Ahead::within(&aheads, today, today);
        let today_games = Ahead::credit(on(today), &stats.today_games);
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
                    Some(played_today)
                } else {
                    measured.then(|| day_total(stats, date) + Ahead::within(&aheads, date, date))
                };
                // Les jeux du jour : ceux de la base, et l'avance du direct.
                let games = if is_today {
                    today_games.iter().map(|g| (g.id, g.active)).collect()
                } else {
                    Ahead::credit_parts(
                        on(date),
                        stats
                            .day_games
                            .iter()
                            .filter(|g| g.date == date)
                            .map(|g| (g.id, g.active)),
                    )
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
            today: played_today,
            week,
            days,
            today_games,
            week_games: Ahead::credit(&aheads, &stats.week_games),
            compare: stats.previous.and_then(|previous| previous.gap(week)),
        }
    }
}
