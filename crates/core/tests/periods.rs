//! Les périodes de l'Historique et la coupure de la comparaison (T060,
//! FR-012). La somme du temps avant la coupure, session à cheval comprise,
//! est testée avec la base (`tdj-store`, `history`).

use std::time::Duration;

use jiff::civil::{Date, DateTime, date};
use tdj_core::platform::Weekday;
use tdj_core::stats::{Baseline, Compare, Period, PeriodKind};

fn period(kind: PeriodKind, day: Date) -> Period {
    Period::containing(kind, day, Weekday::Monday)
}

fn at(day: Date, hour: i8, minute: i8) -> DateTime {
    day.at(hour, minute, 0, 0)
}

/// Le suivi a commencé bien avant toutes les périodes de ces tests.
fn long_ago() -> Option<DateTime> {
    Some(at(date(2020, 1, 1), 9, 0))
}

fn minutes(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

#[test]
fn each_kind_of_period_has_its_previous_one() {
    let week = period(PeriodKind::Week, date(2026, 12, 13));
    assert_eq!(
        (week.first, week.last),
        (date(2026, 12, 7), date(2026, 12, 13))
    );
    let before = week.previous();
    assert_eq!(
        (before.first, before.last),
        (date(2026, 11, 30), date(2026, 12, 6))
    );

    let march = period(PeriodKind::Month, date(2027, 3, 31));
    let february = march.previous();
    assert_eq!(
        (february.first, february.last),
        (date(2027, 2, 1), date(2027, 2, 28))
    );

    let year = period(PeriodKind::Year, date(2026, 6, 1)).previous();
    assert_eq!(
        (year.first, year.last),
        (date(2025, 1, 1), date(2025, 12, 31))
    );
}

#[test]
fn a_past_period_is_compared_with_the_whole_previous_one() {
    let now = at(date(2026, 12, 13), 11, 47);
    let november = period(PeriodKind::Month, date(2026, 11, 5));
    assert_eq!(
        november.baseline(now, long_ago()),
        Some(Baseline {
            period: period(PeriodKind::Month, date(2026, 10, 1)),
            until: None,
        })
    );
}

#[test]
fn the_current_period_is_cut_at_the_same_day_and_hour() {
    let now = at(date(2026, 12, 13), 11, 47);
    let cut = |kind| {
        period(kind, now.date())
            .baseline(now, long_ago())
            .unwrap()
            .until
    };
    assert_eq!(cut(PeriodKind::Week), Some(at(date(2026, 12, 6), 11, 47)));
    assert_eq!(cut(PeriodKind::Month), Some(at(date(2026, 11, 13), 11, 47)));
    assert_eq!(cut(PeriodKind::Year), Some(at(date(2025, 12, 13), 11, 47)));
}

#[test]
fn a_day_missing_from_the_previous_period_becomes_its_last_day() {
    let now = at(date(2027, 3, 31), 22, 10);
    let march = period(PeriodKind::Month, now.date());
    assert_eq!(
        march.baseline(now, long_ago()).unwrap().until,
        Some(at(date(2027, 2, 28), 22, 10))
    );
    let leap = at(date(2028, 2, 29), 8, 0);
    let year = period(PeriodKind::Year, leap.date());
    assert_eq!(
        year.baseline(leap, long_ago()).unwrap().until,
        Some(at(date(2027, 2, 28), 8, 0))
    );
}

#[test]
fn the_cut_follows_the_first_day_of_the_week() {
    let now = at(date(2026, 12, 13), 11, 47);
    let sunday_weeks = Period::containing(PeriodKind::Week, now.date(), Weekday::Sunday);
    let baseline = sunday_weeks.baseline(now, long_ago()).unwrap();
    assert_eq!(baseline.period.first, date(2026, 12, 6));
    assert_eq!(baseline.until, Some(at(date(2026, 12, 6), 11, 47)));
}

#[test]
fn a_previous_period_tracked_in_part_is_not_compared() {
    let now = at(date(2026, 12, 13), 11, 47);
    let month = period(PeriodKind::Month, now.date());
    // Suivi commencé le 2 novembre : le 1er compterait pour zéro.
    assert_eq!(month.baseline(now, Some(at(date(2026, 11, 2), 9, 0))), None);
    // Commencé le 1er, même dans l'après-midi : le mois d'avant est suivi.
    assert!(
        month
            .baseline(now, Some(at(date(2026, 11, 1), 15, 0)))
            .is_some()
    );
    // Rien de mesuré : rien à comparer.
    assert_eq!(month.baseline(now, None), None);
}

#[test]
fn the_gap_is_told_in_words_not_signs() {
    assert_eq!(
        Compare::of(minutes(700), minutes(555)),
        Some(Compare::More(minutes(145)))
    );
    assert_eq!(
        Compare::of(minutes(555), minutes(700)),
        Some(Compare::Less(minutes(145)))
    );
    assert_eq!(
        Compare::of(minutes(700), minutes(700) + Duration::from_secs(59)),
        Some(Compare::Same)
    );
    assert_eq!(
        Compare::of(minutes(1), Duration::ZERO),
        Some(Compare::More(minutes(1)))
    );
    assert_eq!(Compare::of(Duration::ZERO, Duration::ZERO), None);
}
