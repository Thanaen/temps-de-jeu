use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::{Date, date};
use tdj_core::model::GameId;
use tdj_core::platform::Weekday;
use tdj_core::protocol::CurrentSession;
use tdj_core::stats::{Baseline, Compare, Period, Previous};
use tdj_core::week::Week;
use tdj_store::{DayGame, DayTotal, GameTotal, OpenSession, WeekStats};

use super::model::HomeView;
use crate::feed::LiveNow;

const MIN: Duration = Duration::from_secs(60);

fn minutes(n: u64) -> Duration {
    MIN * n as u32
}

fn game(id: i64, name: &str, n: u64) -> GameTotal {
    GameTotal {
        id: GameId(id),
        name: name.into(),
        active: minutes(n),
    }
}

/// La semaine d'avant celle du samedi 5 décembre, à ce stade, et son temps.
fn previous(total: Duration) -> Previous {
    let week = Period::week(Week::containing(SATURDAY, Weekday::Monday)).previous();
    Previous {
        baseline: Baseline {
            period: week,
            until: Some(date(2026, 11, 28).at(21, 36, 0, 0)),
        },
        total,
    }
}

fn day(date: Date, n: u64) -> DayTotal {
    DayTotal {
        date,
        active: minutes(n),
    }
}

const SATURDAY: Date = date(2026, 12, 5);

/// La semaine du lundi 30 novembre 2026, vue le samedi 5 décembre : lundi
/// 90 min, mardi rien, mercredi 130, jeudi 75, vendredi 280, samedi 125.
fn week() -> WeekStats {
    WeekStats {
        today: SATURDAY,
        week: Week::containing(SATURDAY, Weekday::Monday),
        tracking_start: Some(date(2026, 10, 12).at(10, 0, 0, 0)),
        days: vec![
            day(date(2026, 11, 30), 90),
            day(date(2026, 12, 2), 130),
            day(date(2026, 12, 3), 75),
            day(date(2026, 12, 4), 280),
            day(SATURDAY, 125),
        ],
        day_games: [
            (date(2026, 11, 30), [(1, 60), (2, 30)].as_slice()),
            (date(2026, 12, 2), &[(2, 100), (4, 30)]),
            (date(2026, 12, 3), &[(3, 40), (4, 35)]),
            (date(2026, 12, 4), &[(1, 166), (2, 85), (3, 29)]),
            (SATURDAY, &[(1, 84), (3, 41)]),
        ]
        .into_iter()
        .flat_map(|(date, games)| {
            games.iter().map(move |&(id, n)| DayGame {
                date,
                id: GameId(id),
                active: minutes(n),
            })
        })
        .collect(),
        today_games: vec![game(1, "Astérie", 84), game(3, "Orbite basse", 41)],
        week_games: vec![
            game(1, "Astérie", 310),
            game(2, "Rouille & Braise", 215),
            game(3, "Orbite basse", 110),
            game(4, "Le Dernier Phare", 65),
        ],
        previous: Some(previous(minutes(555))),
        open: Vec::new(),
    }
}

/// Un message de l'agent de `on`, avec une session de `game` commencée
/// `started_on`.
fn playing_on(on: Date, started_on: Date, game: i64, name: &str, today_minutes: u64) -> LiveNow {
    LiveNow {
        current: Some(CurrentSession {
            game_id: GameId(game),
            name: name.into(),
            session_started_at: 0,
            active_ms: 84 * 60_000,
        }),
        today_active_ms: (today_minutes * 60_000) as i64,
        on: Some(on),
        session_started_on: Some(started_on),
        unrecognized_pending: 0,
        degraded: false,
        autostart_disabled: false,
        update_available: None,
        update_ready: false,
    }
}

fn playing(game: i64, name: &str, today_minutes: u64) -> LiveNow {
    playing_on(SATURDAY, SATURDAY, game, name, today_minutes)
}

fn shown(view: &HomeView) -> Vec<Option<u64>> {
    view.days
        .iter()
        .map(|d| d.active.map(|a| a.as_secs() / 60))
        .collect()
}

#[test]
fn the_week_is_summed_from_its_games_and_its_days() {
    let view = HomeView::compose(&week(), None);
    assert_eq!((view.today, view.week), (minutes(125), minutes(700)));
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
    let by_day: Duration = view.days.iter().filter_map(|d| d.active).sum();
    let by_game: Duration = view.week_games.iter().map(|g| g.active).sum();
    assert_eq!((by_day, by_game), (view.week, view.week));
    assert!(!view.first_launch);
}

#[test]
fn the_gap_with_last_week_is_written_in_words_and_signs_are_never_colors() {
    let mut stats = week();
    let compare = |stats: &WeekStats| HomeView::compose(stats, None).compare.map(|g| g.compare);
    assert_eq!(compare(&stats), Some(Compare::More(minutes(145))));
    stats.previous = Some(previous(minutes(800)));
    assert_eq!(compare(&stats), Some(Compare::Less(minutes(100))));
    // Sous une minute d'écart : autant.
    stats.previous = Some(previous(minutes(700) + Duration::from_secs(59)));
    assert_eq!(compare(&stats), Some(Compare::Same));
    // Pas de semaine d'avant : rien n'est écrit.
    stats.previous = None;
    assert_eq!(compare(&stats), None);
    // Deux zéros : rien non plus.
    let mut quiet = WeekStats::empty(date(2026, 12, 7).at(9, 0, 0, 0), Weekday::Monday);
    quiet.tracking_start = Some(date(2026, 10, 12).at(10, 0, 0, 0));
    quiet.previous = Some(previous(Duration::ZERO));
    assert_eq!(HomeView::compose(&quiet, None).compare, None);
}

#[test]
fn the_session_in_progress_is_added_where_the_base_is_behind() {
    // La base a 125 min aujourd'hui, l'agent en annonce 131 : 6 min d'avance,
    // toutes à Astérie, qui tourne.
    let view = HomeView::compose(&week(), Some(&playing(1, "Astérie", 131)));
    assert_eq!(view.today, minutes(131));
    assert_eq!(view.week, minutes(706));
    assert_eq!(view.days[5].active, Some(minutes(131)));
    assert_eq!(view.today_games[0].active, minutes(90));
    assert_eq!(view.week_games[0].active, minutes(316));
    let by_game: Duration = view.week_games.iter().map(|g| g.active).sum();
    assert_eq!(by_game, view.week);
    // Chaque barre se découpe en jeux qui font son total, la session en
    // cours comprise aujourd'hui.
    assert_eq!(
        view.days[0].games,
        [(GameId(1), minutes(60)), (GameId(2), minutes(30))]
    );
    assert_eq!(
        view.days[5].games,
        [(GameId(1), minutes(90)), (GameId(3), minutes(41))]
    );
    for day in &view.days {
        let parts: Duration = day.games.iter().map(|(_, t)| *t).sum();
        assert_eq!(parts, day.active.unwrap_or_default(), "{day:?}");
    }
    // Sans session, le direct ne change rien : la base est juste.
    let mut idle = playing(1, "Astérie", 140);
    idle.current = None;
    assert_eq!(HomeView::compose(&week(), Some(&idle)).today, minutes(125));
}

#[test]
fn a_session_started_yesterday_does_not_move_today_after_midnight() {
    // Dimanche 6 décembre, juste après minuit : la session d'Astérie a
    // commencé samedi à 21 h. Samedi a déjà ses 3 h dans la base ; dimanche
    // est à zéro, et l'agent dit 0 pour dimanche (FR-054).
    let sunday = date(2026, 12, 6);
    let mut stats = week();
    stats.today = sunday;
    stats.days = vec![day(SATURDAY, 180)];
    stats.today_games.clear();
    stats.week_games = vec![game(1, "Astérie", 180)];
    let live = playing_on(sunday, SATURDAY, 1, "Astérie", 0);
    let view = HomeView::compose(&stats, Some(&live));
    assert_eq!(view.today, Duration::ZERO);
    assert!(view.today_games.is_empty());
    assert_eq!(view.week, minutes(180));
    assert_eq!(view.days[6].active, Some(Duration::ZERO));
}

/// Un jeu ouvert depuis la veille, en premier plan, et un autre depuis
/// aujourd'hui : chacun fait avancer son jour, sa barre et son jeu.
#[test]
fn a_game_opened_today_moves_today_beside_a_session_past_midnight() {
    let friday = date(2026, 12, 4);
    let last_night: Timestamp = "2026-12-04T23:00:00Z".parse().unwrap();
    let morning: Timestamp = "2026-12-05T10:00:00Z".parse().unwrap();
    let open = |started_at, game, name: &str, date, active| OpenSession {
        started_at,
        game: GameId(game),
        name: name.into(),
        date,
        active: minutes(active),
    };
    let mut stats = week();
    stats.open = vec![
        open(last_night, 1, "Astérie", friday, 40),
        open(morning, 3, "Orbite basse", SATURDAY, 41),
    ];
    // La session de vendredi mesure 46 min (40 en base) ; le total du jour
    // de l'agent a 3 min de plus que la base : semaine 700 + 6 + 3, Astérie
    // 310 + 6 (vendredi 166 + 6), Orbite basse 110 + 3 (samedi 41 + 3).
    let live = LiveNow {
        current: Some(CurrentSession {
            game_id: GameId(1),
            name: "Astérie".into(),
            session_started_at: last_night.as_millisecond(),
            active_ms: 46 * 60_000,
        }),
        ..playing_on(SATURDAY, friday, 1, "Astérie", 128)
    };
    let view = HomeView::compose(&stats, Some(&live));
    assert_eq!((view.today, view.week), (minutes(128), minutes(709)));
    assert_eq!(shown(&view)[4..6], [Some(286), Some(128)]);
    let games =
        |games: &[GameTotal]| -> Vec<_> { games.iter().map(|g| (g.id.0, g.active)).collect() };
    assert_eq!(
        games(&view.today_games),
        [(1, minutes(84)), (3, minutes(44))]
    );
    assert_eq!(games(&view.week_games)[0], (1, minutes(316)));
    assert_eq!(games(&view.week_games)[2], (3, minutes(113)));
    assert_eq!(view.days[4].games[0], (GameId(1), minutes(172)));
    for day in &view.days {
        let parts: Duration = day.games.iter().map(|(_, t)| *t).sum();
        assert_eq!(parts, day.active.unwrap_or_default(), "{day:?}");
    }
}

#[test]
fn a_message_from_before_midnight_is_not_counted_twice() {
    // Les stats sont relues pour dimanche ; le dernier message date de samedi
    // 23 h 59 : son total du jour est celui de samedi, déjà dans la base.
    let sunday = date(2026, 12, 6);
    let mut stats = week();
    stats.today = sunday;
    stats.days = vec![day(SATURDAY, 180)];
    stats.today_games.clear();
    stats.week_games = vec![game(1, "Astérie", 180)];
    let stale = playing_on(SATURDAY, SATURDAY, 1, "Astérie", 180);
    let view = HomeView::compose(&stats, Some(&stale));
    assert_eq!((view.today, view.week), (Duration::ZERO, minutes(180)));
}

#[test]
fn a_session_started_today_moves_the_week_when_midnight_opens_it() {
    // Lundi matin : la semaine vient de s'ouvrir et la session d'hier soir
    // n'y entre pas ; celle de ce matin y entre.
    let monday = date(2026, 12, 7);
    let stats = WeekStats {
        today: monday,
        week: Week::containing(monday, Weekday::Monday),
        tracking_start: Some(date(2026, 10, 12).at(10, 0, 0, 0)),
        days: vec![],
        day_games: vec![],
        today_games: vec![],
        week_games: vec![],
        previous: Some(previous(minutes(700))),
        open: vec![],
    };
    let last_night = playing_on(monday, SATURDAY, 1, "Astérie", 0);
    assert_eq!(
        HomeView::compose(&stats, Some(&last_night)).week,
        Duration::ZERO
    );
    let this_morning = playing_on(monday, monday, 1, "Astérie", 12);
    let view = HomeView::compose(&stats, Some(&this_morning));
    assert_eq!((view.today, view.week), (minutes(12), minutes(12)));
}

#[test]
fn a_game_not_yet_written_to_the_base_joins_the_ranking() {
    let mut stats = week();
    stats.today_games.clear();
    stats.week_games.truncate(1);
    stats.days = vec![day(date(2026, 11, 30), 310)];
    let view = HomeView::compose(&stats, Some(&playing(9, "Nouveau", 12)));
    assert_eq!(view.today_games, [game(9, "Nouveau", 12)]);
    assert_eq!(view.week_games[1], game(9, "Nouveau", 12));
    assert_eq!(view.week, minutes(322));
}

#[test]
fn days_before_the_tracking_started_have_neither_zero_nor_bar() {
    let mut stats = week();
    stats.tracking_start = Some(date(2026, 12, 3).at(18, 0, 0, 0));
    stats.days.retain(|d| d.date >= date(2026, 12, 3));
    let view = HomeView::compose(&stats, None);
    assert_eq!(
        shown(&view),
        [None, None, None, Some(75), Some(280), Some(125), None]
    );
}

#[test]
fn first_launch_is_the_same_screen_at_zero() {
    let stats = WeekStats::empty(SATURDAY.at(10, 0, 0, 0), Weekday::Monday);
    let view = HomeView::compose(&stats, None);
    assert!(view.first_launch);
    assert_eq!((view.today, view.week), (Duration::ZERO, Duration::ZERO));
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
    stats.previous = Some(previous(Duration::ZERO));
    let view = HomeView::compose(&stats, None);
    assert!(!view.first_launch);
    assert_eq!(shown(&view), [Some(0), None, None, None, None, None, None]);
    assert_eq!(view.compare, None);
}
