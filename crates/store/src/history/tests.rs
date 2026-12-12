use std::time::Duration;

use jiff::civil::date;

use crate::test_history::*;

fn days(period: &crate::HistoryPeriod) -> Vec<(String, u64)> {
    period
        .days
        .iter()
        .map(|d| (d.date.to_string(), half_hours(d.active)))
        .collect()
}

#[test]
fn a_month_lists_its_days_and_games() {
    let history = history();
    let november = history.read.history_month(date(2026, 11, 17)).unwrap();
    assert_eq!(
        (november.first, november.last),
        (date(2026, 11, 1), date(2026, 11, 30))
    );
    assert_eq!(
        days(&november),
        [
            ("2026-11-24".to_owned(), 6),
            ("2026-11-28".to_owned(), 2),
            ("2026-11-30".to_owned(), 2),
        ]
    );
    assert_eq!(november.total(), hours(5));
    let games: Vec<_> = november.games.iter().map(|g| g.id).collect();
    assert_eq!(games, [history.asterie]);
    // La somme de la liste est le total des jours (DESIGN.md, règle 16).
    let by_game: Duration = november.games.iter().map(|g| g.active).sum();
    assert_eq!(by_game, november.total());
}

#[test]
fn the_tracking_start_marks_the_days_before_it() {
    let history = history();
    let december = history.read.history_month(date(2026, 12, 5)).unwrap();
    let start = december.tracking_start.unwrap();
    assert_eq!(start.date(), date(2026, 11, 24), "la première session");
}

#[test]
fn a_year_adds_its_months() {
    let history = history();
    let year = history.read.history_year(date(2026, 6, 1)).unwrap();
    assert_eq!(
        (year.first, year.last),
        (date(2026, 1, 1), date(2026, 12, 31))
    );
    let months: Vec<_> = year
        .months()
        .iter()
        .map(|m| (m.date.to_string(), half_hours(m.active)))
        .collect();
    // Novembre : 3 h + 1 h + 1 h ; décembre : 30 min + 2 h + 1 h.
    assert_eq!(
        months,
        [("2026-11-01".to_owned(), 10), ("2026-12-01".to_owned(), 7)]
    );
    assert_eq!(year.total(), year.months().iter().map(|m| m.active).sum());
}

#[test]
fn a_session_past_midnight_counts_on_the_day_it_started() {
    let history = history();
    // Commencée le samedi 5 à 23 h, finie le dimanche à 1 h (FR-054).
    history.play(history.orbite, "2026-12-05", 23 * HOUR, 0, 2 * HOUR);
    let week = history
        .read
        .history_period(date(2026, 12, 5), date(2026, 12, 6))
        .unwrap();
    assert_eq!(days(&week), [("2026-12-05".to_owned(), 4)]);
    let sunday = history.read.day_sessions(date(2026, 12, 6)).unwrap();
    assert!(sunday.is_empty());
    let saturday = history.read.day_sessions(date(2026, 12, 5)).unwrap();
    assert_eq!(saturday.len(), 1);
    assert_eq!(saturday[0].started.to_string(), "2026-12-05T23:00:00");
    assert_eq!(saturday[0].ended.to_string(), "2026-12-06T01:00:00");
}

#[test]
fn the_sessions_of_a_day_come_in_order_under_their_game() {
    let history = history();
    // Le vendredi 4 : Orbite basse à 18 h, Astérie à 20 h.
    let friday = history.read.day_sessions(date(2026, 12, 4)).unwrap();
    let list: Vec<_> = friday
        .iter()
        .map(|s| {
            (
                s.name.as_str(),
                s.started.time().to_string(),
                half_hours(s.active),
            )
        })
        .collect();
    assert_eq!(
        list,
        [
            ("Orbite basse", "18:00:00".to_owned(), 2),
            ("Astérie", "20:00:00".to_owned(), 4),
        ]
    );
    assert!(friday.iter().all(|s| !s.is_open));
}

#[test]
fn a_merged_game_shows_under_the_game_that_absorbed_it() {
    let history = history();
    history.sql(
        "UPDATE game SET merged_into = ?1 WHERE id = ?2",
        [history.asterie.0, history.prototype.0],
    );
    let thursday = history.read.day_sessions(date(2026, 12, 3)).unwrap();
    assert_eq!(thursday.len(), 1);
    assert_eq!(thursday[0].game, history.asterie);
    assert_eq!(thursday[0].name, "Astérie");
}

#[test]
fn a_deleted_session_is_not_listed() {
    let history = history();
    history.sql(
        "UPDATE session SET purge_after = 1 WHERE local_date = '2026-12-03'",
        [],
    );
    assert!(
        history
            .read
            .day_sessions(date(2026, 12, 3))
            .unwrap()
            .is_empty()
    );
    let december = history.read.history_month(date(2026, 12, 1)).unwrap();
    assert!(december.days.iter().all(|d| d.date != date(2026, 12, 3)));
}
