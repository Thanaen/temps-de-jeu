use std::time::Duration;

use jiff::civil::{Date, date};

use crate::HistoryDetail;

use crate::test_history::*;

fn month(history: &History, first: Date, detail: HistoryDetail) -> crate::HistoryPeriod {
    history
        .read
        .history_period(first, first.last_of_month(), detail)
        .unwrap()
}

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
    let november = month(&history, date(2026, 11, 1), HistoryDetail::Games);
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
    let december = month(&history, date(2026, 12, 1), HistoryDetail::Games);
    let start = december.tracking_start.unwrap();
    assert_eq!(start.date(), date(2026, 11, 24), "la première session");
}

#[test]
fn the_period_brings_the_games_or_the_sessions_of_a_day() {
    let history = history();
    let year = history
        .read
        .history_period(date(2026, 1, 1), date(2026, 12, 31), HistoryDetail::Games)
        .unwrap();
    assert!(year.sessions.is_empty());
    let games: Vec<_> = year.games.iter().map(|g| g.id).collect();
    assert_eq!(games.len(), 3, "Astérie, Orbite basse, Prototype Lumen");
    let by_game: Duration = year.games.iter().map(|g| g.active).sum();
    assert_eq!(by_game, year.total());
    let friday = month(
        &history,
        date(2026, 12, 1),
        HistoryDetail::Day(date(2026, 12, 4)),
    );
    assert!(friday.games.is_empty());
    assert_eq!(friday.sessions.len(), 2);
}

#[test]
fn a_session_past_midnight_counts_on_the_day_it_started() {
    let history = history();
    // Commencée le samedi 5 à 23 h, finie le dimanche à 1 h (FR-054).
    history.play(history.orbite, "2026-12-05", 23 * HOUR, 0, 2 * HOUR);
    let week = history
        .read
        .history_period(date(2026, 12, 5), date(2026, 12, 6), HistoryDetail::Games)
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
    let december = month(&history, date(2026, 12, 1), HistoryDetail::Games);
    assert!(december.days.iter().all(|d| d.date != date(2026, 12, 3)));
}

#[test]
fn a_month_or_a_year_does_not_read_the_whole_history() {
    let steps = |days, first: Date, last: Date, detail| {
        let (_dir, mut read) = long_history(days);
        vm_steps(&mut read, |read| {
            let period = read.history_period(first, last, detail).unwrap();
            assert!(period.tracking_start.is_some());
        })
    };
    let month = (
        date(2026, 12, 1),
        date(2026, 12, 31),
        HistoryDetail::Day(date(2026, 12, 4)),
    );
    let year = (date(2026, 1, 1), date(2026, 12, 31), HistoryDetail::Games);
    for (first, last, detail) in [month, year] {
        let (short, long) = (
            steps(400, first, last, detail),
            steps(4000, first, last, detail),
        );
        assert!(
            long < short * 2,
            "{detail:?} : {short} pas sur 400 jours, {long} sur 4 000"
        );
    }
}
