use std::time::Duration;

use jiff::civil::{Date, DateTime, date};
use tdj_core::platform::Weekday;
use tdj_core::stats::{Period, PeriodKind};

use crate::HistoryDetail;

use crate::test_history::*;

/// L'heure qu'il est dans ces tests : le samedi 5 décembre 2026 à midi.
fn noon() -> DateTime {
    date(2026, 12, 5).at(12, 0, 0, 0)
}

fn period(kind: PeriodKind, day: Date) -> Period {
    Period::containing(kind, day, Weekday::Monday)
}

fn month(history: &History, first: Date, detail: HistoryDetail) -> crate::HistoryPeriod {
    month_at(history, first, noon(), detail)
}

fn month_at(
    history: &History,
    first: Date,
    now: DateTime,
    detail: HistoryDetail,
) -> crate::HistoryPeriod {
    history
        .read
        .history_period(period(PeriodKind::Month, first), now, detail)
        .unwrap()
}

/// Une session d'Astérie de `active_ms`, le jour `day` à `hour` h (UTC).
fn play_at(history: &History, day: Date, hour: i64, active_ms: i64) {
    // `play` compte à partir de SATURDAY, le 5 décembre à minuit.
    let days = date(2026, 12, 5).until(day).unwrap().get_days();
    history.play(
        history.asterie,
        &day.to_string(),
        i64::from(days) * 24 * HOUR + hour * HOUR,
        0,
        active_ms,
    );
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
        .history_period(
            period(PeriodKind::Year, date(2026, 1, 1)),
            noon(),
            HistoryDetail::Games,
        )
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
        .history_period(
            period(PeriodKind::Week, date(2026, 12, 5)),
            noon(),
            HistoryDetail::Games,
        )
        .unwrap();
    // Avec la semaine du fixture : lundi 30, jeudi 3 et vendredi 4.
    assert_eq!(
        days(&week),
        [
            ("2026-11-30".to_owned(), 2),
            ("2026-12-03".to_owned(), 1),
            ("2026-12-04".to_owned(), 6),
            ("2026-12-05".to_owned(), 4),
        ]
    );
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

/// La session restée ouverte se lit avec toute période, quel que soit le
/// jour choisi : l'écran fait avancer le jour où elle compte s'il l'affiche.
#[test]
fn a_period_lists_the_open_sessions_whatever_the_day_chosen() {
    let history = history();
    history.sql(
        "UPDATE session SET is_open = 1 WHERE origin_game_id = ?1 AND local_date = '2026-12-04'",
        [history.asterie.0],
    );
    let december = month(
        &history,
        date(2026, 12, 1),
        HistoryDetail::Day(noon().date()),
    );
    let open: Vec<_> = december
        .open
        .iter()
        .map(|o| {
            (
                o.game,
                o.name.as_str(),
                o.date.to_string(),
                half_hours(o.active),
            )
        })
        .collect();
    assert_eq!(
        open,
        [(history.asterie, "Astérie", "2026-12-04".to_owned(), 4)]
    );
    assert_eq!(
        december.open[0].started_at.to_string(),
        "2026-12-04T20:00:00Z"
    );
    let november = month(&history, date(2026, 11, 1), HistoryDetail::Games);
    assert_eq!(november.open, december.open);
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
    let steps = |days, shown: Period, detail| {
        let (_dir, mut read) = long_history(days);
        vm_steps(&mut read, |read| {
            let period = read.history_period(shown, noon(), detail).unwrap();
            assert!(period.tracking_start.is_some());
            assert!(period.previous.is_some(), "la période d'avant est suivie");
        })
    };
    let month = (
        period(PeriodKind::Month, date(2026, 12, 1)),
        HistoryDetail::Day(date(2026, 12, 4)),
    );
    let year = (
        period(PeriodKind::Year, date(2026, 1, 1)),
        HistoryDetail::Games,
    );
    for (shown, detail) in [month, year] {
        let (short, long) = (steps(800, shown, detail), steps(8000, shown, detail));
        assert!(
            long < short * 2,
            "{detail:?} : {short} pas sur 800 jours, {long} sur 8 000"
        );
    }
}

#[test]
fn a_past_month_is_compared_with_the_whole_month_before() {
    let history = history();
    play_at(&history, date(2026, 10, 1), 10, 2 * HOUR);
    play_at(&history, date(2026, 10, 31), 22, HOUR);
    let november = month(&history, date(2026, 11, 1), HistoryDetail::Games);
    assert_eq!(november.total(), hours(5));
    assert_eq!(november.previous.map(|p| p.total), Some(hours(3)));
}

#[test]
fn the_current_month_is_compared_up_to_the_same_day_and_hour() {
    let history = history();
    play_at(&history, date(2026, 11, 1), 10, HOUR);
    // À cheval sur la coupure : de 20 h à 22 h le 4 novembre, vue le
    // 4 décembre à 20 h 30, elle ne compte que sa première demi-heure.
    play_at(&history, date(2026, 11, 4), 20, 2 * HOUR);
    let now = date(2026, 12, 4).at(20, 30, 0, 0);
    let december = month_at(&history, date(2026, 12, 1), now, HistoryDetail::Games);
    // Le 1er (1 h) et la demi-heure ; pas les sessions du fixture, plus
    // tard dans le mois (24 novembre, 3 h ; 28, 1 h ; 30, 1 h).
    assert_eq!(
        december.previous.map(|p| p.total),
        Some(hours(1) + hours(1) / 2)
    );
    // Le même mois, vu une fois fini : tout novembre, 1 + 2 + 3 + 1 + 1 h.
    let later = month_at(
        &history,
        date(2026, 12, 1),
        date(2027, 1, 2).at(9, 0, 0, 0),
        HistoryDetail::Games,
    );
    assert_eq!(later.previous.map(|p| p.total), Some(hours(8)));
}

#[test]
fn the_current_year_is_compared_up_to_the_same_day_and_hour() {
    let history = history();
    play_at(&history, date(2025, 1, 1), 10, HOUR);
    // Le 5 décembre 2025 à 13 h : après midi, elle ne compte pas encore.
    play_at(&history, date(2025, 12, 5), 13, HOUR);
    let year = history
        .read
        .history_period(
            period(PeriodKind::Year, date(2026, 1, 1)),
            noon(),
            HistoryDetail::Games,
        )
        .unwrap();
    assert_eq!(year.previous.map(|p| p.total), Some(hours(1)));
}

#[test]
fn a_month_before_tracked_in_part_is_not_compared() {
    let history = history();
    // Le suivi commence le 24 novembre : le 1er compterait pour zéro.
    let december = month(&history, date(2026, 12, 1), HistoryDetail::Games);
    assert_eq!(december.previous, None);
    let first = month(&history, date(2026, 11, 1), HistoryDetail::Games);
    assert_eq!(first.previous, None);
}
