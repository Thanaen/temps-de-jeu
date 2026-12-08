//! Ce que l'accueil affiche, calculé avant le dessin.
//!
//! Deux sources : les agrégats de la base ([`Stats`], relus à `data_changed`)
//! et l'état en direct de l'agent ([`LiveNow`]). Entre deux écritures de
//! l'agent (toutes les minutes), la base retarde sur la session en cours :
//! l'avance du direct sur la base est ajoutée au jour, à la semaine, au jeu en
//! cours et à la barre d'aujourd'hui, pour que les totaux se recoupent
//! (DESIGN.md, règle 16).

use jiff::civil::Date;
use tdj_core::platform::Weekday;
use tdj_core::week::{Week, key};
use tdj_store::{DayTotal, GameTotal, ReadStore};

use crate::chart::ChartDay;
use crate::clock::LocalNow;
use crate::feed::LiveNow;

const DAY_MS: i64 = 24 * 3_600_000;
/// En dessous, deux périodes sont « autant » (design-system.md, section 5).
const SAME_BELOW_MS: i64 = 60_000;

/// Ce que la base sait, pour la semaine en cours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    pub today: Date,
    pub week: Week,
    /// Début du suivi : la date de la première session comptée.
    pub first_date: Option<String>,
    pub days: Vec<DayTotal>,
    pub today_games: Vec<GameTotal>,
    pub week_games: Vec<GameTotal>,
    /// Temps de la semaine d'avant, arrêté au même jour et à la même heure ;
    /// `None` si cette semaine-là n'existe pas (avant le début du suivi).
    pub previous_stage_ms: Option<i64>,
}

impl Stats {
    pub fn load(
        store: &ReadStore,
        now: &LocalNow,
        first_weekday: Weekday,
    ) -> tdj_store::Result<Stats> {
        let week = Week::containing(now.date, first_weekday);
        let (first, last) = (key(week.first()), key(week.last()));
        let today = key(now.date);
        let first_date = store.first_session_date()?;
        let previous_stage_ms = match &first_date {
            Some(start) if *start < first => {
                let previous = week.weeks_before(1);
                // Même jour, même heure, une semaine plus tôt.
                let stage = now.wall_ms - 7 * DAY_MS;
                let games = store.game_totals(
                    &key(previous.first()),
                    &key(previous.last()),
                    Some(stage),
                )?;
                Some(games.iter().map(|g| g.active_ms).sum())
            }
            _ => None,
        };
        Ok(Stats {
            today: now.date,
            week,
            days: store.daily_totals(&first, &last)?,
            today_games: store.game_totals(&today, &today, None)?,
            week_games: store.game_totals(&first, &last, None)?,
            first_date,
            previous_stage_ms,
        })
    }

    /// Ce qu'on affiche tant que la base n'a pas pu être lue : rien de mesuré.
    pub fn empty(now: &LocalNow, first_weekday: Weekday) -> Stats {
        Stats {
            today: now.date,
            week: Week::containing(now.date, first_weekday),
            first_date: None,
            days: Vec::new(),
            today_games: Vec::new(),
            week_games: Vec::new(),
            previous_stage_ms: None,
        }
    }

    /// Rien n'a encore été mesuré : le premier lancement.
    pub fn is_first_launch(&self) -> bool {
        self.first_date.is_none()
    }

    fn day_ms(&self, date: Date) -> i64 {
        let key = key(date);
        self.days
            .iter()
            .find(|d| d.date == key)
            .map_or(0, |d| d.active_ms)
    }
}

/// Écart avec la semaine d'avant, à ce stade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    Same,
    More(i64),
    Less(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeView {
    pub first_launch: bool,
    pub today_ms: i64,
    pub week_ms: i64,
    pub days: Vec<ChartDay>,
    pub today_games: Vec<GameTotal>,
    pub week_games: Vec<GameTotal>,
    pub compare: Option<Compare>,
}

impl HomeView {
    pub fn compose(stats: &Stats, live: Option<&LiveNow>) -> HomeView {
        let store_today = stats.day_ms(stats.today);
        // L'avance du direct sur la base, pendant une session seulement : sans
        // session, ce que la base sait est ce qu'il y a.
        let ahead = live
            .filter(|l| l.current.is_some())
            .map_or(0, |l| (l.today_active_ms - store_today).max(0));
        let current = live.and_then(|l| l.current.as_ref());
        let credit = |games: &[GameTotal]| -> Vec<GameTotal> {
            let mut games = games.to_vec();
            if ahead > 0
                && let Some(current) = current
            {
                match games.iter_mut().find(|g| g.id == current.game_id) {
                    Some(game) => game.active_ms += ahead,
                    None => games.push(GameTotal {
                        id: current.game_id,
                        name: current.name.clone(),
                        active_ms: ahead,
                    }),
                }
                games.sort_by(|a, b| {
                    b.active_ms
                        .cmp(&a.active_ms)
                        .then_with(|| a.name.cmp(&b.name))
                        .then_with(|| a.id.0.cmp(&b.id.0))
                });
            }
            games
        };
        let week_store: i64 = stats.week_games.iter().map(|g| g.active_ms).sum();
        let week_ms = week_store + ahead;
        let days = stats
            .week
            .days()
            .into_iter()
            .map(|date| {
                let today = date == stats.today;
                // Ni à venir, ni d'avant le début du suivi : ni zéro, ni barre.
                let measured = date <= stats.today
                    && stats
                        .first_date
                        .as_ref()
                        .is_some_and(|first| *first <= key(date));
                // Aujourd'hui est mesuré, même à zéro : l'accueil le montre dès le
                // premier lancement.
                let active_ms = if today {
                    Some(store_today + ahead)
                } else {
                    measured.then(|| stats.day_ms(date))
                };
                ChartDay {
                    date,
                    active_ms,
                    today,
                }
            })
            .collect();
        HomeView {
            first_launch: stats.is_first_launch() && ahead == 0,
            today_ms: store_today + ahead,
            week_ms,
            days,
            today_games: credit(&stats.today_games),
            week_games: credit(&stats.week_games),
            compare: stats.previous_stage_ms.and_then(|previous| {
                if week_ms == 0 && previous == 0 {
                    None
                } else if (week_ms - previous).abs() < SAME_BELOW_MS {
                    Some(Compare::Same)
                } else if week_ms > previous {
                    Some(Compare::More(week_ms - previous))
                } else {
                    Some(Compare::Less(previous - week_ms))
                }
            }),
        }
    }
}
