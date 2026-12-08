use jiff::civil::date;
use tdj_core::model::GameId;
use tdj_core::platform::Weekday;
use tdj_core::protocol::CurrentSession;
use tdj_core::week::Week;
use tdj_store::{DayTotal, GameTotal};

use super::model::{Compare, HomeView, Stats};
use crate::feed::LiveNow;

const MIN: i64 = 60_000;

fn game(id: i64, name: &str, minutes: i64) -> GameTotal {
    GameTotal {
        id: GameId(id),
        name: name.into(),
        active_ms: minutes * MIN,
    }
}

/// La semaine du lundi 30 novembre 2026, vue le samedi 5 décembre : lundi
/// 90 min, mardi rien, mercredi 130, jeudi 75, vendredi 280, samedi 125.
fn week() -> Stats {
    let day = |d: &str, minutes: i64| DayTotal {
        date: d.into(),
        active_ms: minutes * MIN,
    };
    Stats {
        today: date(2026, 12, 5),
        week: Week::containing(date(2026, 12, 5), Weekday::Monday),
        first_date: Some("2026-10-12".into()),
        days: vec![
            day("2026-11-30", 90),
            day("2026-12-02", 130),
            day("2026-12-03", 75),
            day("2026-12-04", 280),
            day("2026-12-05", 125),
        ],
        today_games: vec![game(1, "Astérie", 84), game(3, "Orbite basse", 41)],
        week_games: vec![
            game(1, "Astérie", 310),
            game(2, "Rouille & Braise", 215),
            game(3, "Orbite basse", 110),
            game(4, "Le Dernier Phare", 65),
        ],
        previous_stage_ms: Some(555 * MIN),
    }
}

fn playing(game: i64, name: &str, today_minutes: i64) -> LiveNow {
    LiveNow {
        current: Some(CurrentSession {
            game_id: GameId(game),
            name: name.into(),
            session_started_at: 0,
            active_ms: 84 * MIN,
        }),
        today_active_ms: today_minutes * MIN,
        unrecognized_pending: 0,
        degraded: false,
        autostart_disabled: false,
        update_available: None,
    }
}

fn shown(view: &HomeView) -> Vec<Option<i64>> {
    view.days
        .iter()
        .map(|d| d.active_ms.map(|ms| ms / MIN))
        .collect()
}

#[test]
fn the_week_is_summed_from_its_games_and_its_days() {
    let view = HomeView::compose(&week(), None);
    assert_eq!((view.today_ms, view.week_ms), (125 * MIN, 700 * MIN));
    // Lundi à samedi mesurés, dimanche à venir : ni zéro ni barre.
    assert_eq!(
        shown(&view),
        [
            Some(90),
            Some(0),
            Some(130),
            Some(75),
            Some(280),
            Some(125),
            None
        ]
    );
    assert!(view.days[5].today && !view.days[4].today);
    // Les totaux se recoupent (DESIGN.md, règle 16).
    let by_day: i64 = view.days.iter().filter_map(|d| d.active_ms).sum();
    let by_game: i64 = view.week_games.iter().map(|g| g.active_ms).sum();
    assert_eq!((by_day, by_game), (view.week_ms, view.week_ms));
    assert!(!view.first_launch);
}

#[test]
fn the_gap_with_last_week_is_written_in_words_and_signs_are_never_colors() {
    let mut stats = week();
    let compare = |stats: &Stats| HomeView::compose(stats, None).compare;
    assert_eq!(compare(&stats), Some(Compare::More(145 * MIN)));
    stats.previous_stage_ms = Some(800 * MIN);
    assert_eq!(compare(&stats), Some(Compare::Less(100 * MIN)));
    // Sous une minute d'écart : autant.
    stats.previous_stage_ms = Some(700 * MIN + 59_000);
    assert_eq!(compare(&stats), Some(Compare::Same));
    // Pas de semaine d'avant : rien n'est écrit.
    stats.previous_stage_ms = None;
    assert_eq!(compare(&stats), None);
    // Deux zéros : rien non plus.
    let mut quiet = Stats::empty(
        &crate::clock::LocalNow {
            date: date(2026, 12, 7),
            wall_ms: 0,
        },
        Weekday::Monday,
    );
    quiet.first_date = Some("2026-10-12".into());
    quiet.previous_stage_ms = Some(0);
    assert_eq!(HomeView::compose(&quiet, None).compare, None);
}

#[test]
fn the_session_in_progress_is_added_where_the_base_is_behind() {
    // La base a 125 min aujourd'hui, l'agent en annonce 131 : 6 min d'avance,
    // toutes à Astérie, qui tourne.
    let view = HomeView::compose(&week(), Some(&playing(1, "Astérie", 131)));
    assert_eq!(view.today_ms, 131 * MIN);
    assert_eq!(view.week_ms, 706 * MIN);
    assert_eq!(view.days[5].active_ms, Some(131 * MIN));
    assert_eq!(view.today_games[0].active_ms, 90 * MIN);
    assert_eq!(view.week_games[0].active_ms, 316 * MIN);
    let by_game: i64 = view.week_games.iter().map(|g| g.active_ms).sum();
    assert_eq!(by_game, view.week_ms);
    // Sans session, le direct ne change rien : la base est juste.
    let mut idle = playing(1, "Astérie", 140);
    idle.current = None;
    assert_eq!(HomeView::compose(&week(), Some(&idle)).today_ms, 125 * MIN);
}

#[test]
fn a_game_not_yet_written_to_the_base_joins_the_ranking() {
    let mut stats = week();
    stats.today_games.clear();
    stats.week_games.truncate(1);
    stats.days = vec![DayTotal {
        date: "2026-11-30".into(),
        active_ms: 310 * MIN,
    }];
    let view = HomeView::compose(&stats, Some(&playing(9, "Nouveau", 12)));
    assert_eq!(view.today_games, [game(9, "Nouveau", 12)]);
    assert_eq!(view.week_games[1], game(9, "Nouveau", 12));
    assert_eq!(view.week_ms, 322 * MIN);
}

#[test]
fn days_before_the_tracking_started_have_neither_zero_nor_bar() {
    let mut stats = week();
    stats.first_date = Some("2026-12-03".into());
    stats.days.retain(|d| d.date.as_str() >= "2026-12-03");
    let view = HomeView::compose(&stats, None);
    assert_eq!(
        shown(&view),
        [None, None, None, Some(75), Some(280), Some(125), None]
    );
    // Le suivi a commencé cette semaine : pas de semaine d'avant à comparer.
    stats.previous_stage_ms = None;
    assert_eq!(HomeView::compose(&stats, None).compare, None);
}

#[test]
fn first_launch_is_the_same_screen_at_zero() {
    let now = crate::clock::LocalNow {
        date: date(2026, 12, 5),
        wall_ms: 0,
    };
    let view = HomeView::compose(&Stats::empty(&now, Weekday::Monday), None);
    assert!(view.first_launch);
    assert_eq!((view.today_ms, view.week_ms), (0, 0));
    // Seul aujourd'hui existe, à zéro : la même structure, rien ne bougera.
    assert_eq!(shown(&view), [None, None, None, None, None, Some(0), None]);
    assert!(view.today_games.is_empty() && view.week_games.is_empty());
}

#[test]
fn a_week_with_nothing_played_is_not_a_first_launch() {
    // Lundi matin : la bibliothèque existe, rien n'est joué cette semaine.
    let mut stats = week();
    stats.today = date(2026, 12, 7);
    stats.week = Week::containing(stats.today, Weekday::Monday);
    stats.days.clear();
    stats.today_games.clear();
    stats.week_games.clear();
    stats.previous_stage_ms = Some(0);
    let view = HomeView::compose(&stats, None);
    assert!(!view.first_launch);
    assert_eq!(shown(&view), [Some(0), None, None, None, None, None, None]);
    assert_eq!(view.compare, None);
}
