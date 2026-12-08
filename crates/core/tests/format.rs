//! Durées et nombres écrits comme le veut `DESIGN.md` (T039).

use std::time::Duration;

use tdj_core::format::{Lang, NBSP, duration, duration_spoken, number};

fn minutes(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

/// Remplace les espaces insécables par `~` pour que les attentes les montrent.
fn visible(text: &str) -> String {
    text.replace(NBSP, "~")
}

#[test]
fn durations_are_written_in_hours_and_minutes() {
    assert_eq!(visible(&duration(minutes(125), Lang::Fr)), "2~h~05");
    assert_eq!(visible(&duration(minutes(41), Lang::Fr)), "41~min");
    assert_eq!(visible(&duration(minutes(60), Lang::Fr)), "1~h~00");
    assert_eq!(visible(&duration(minutes(59), Lang::Fr)), "59~min");
}

#[test]
fn seconds_are_never_shown_and_never_round_up() {
    let almost = Duration::from_secs(41 * 60 + 59);
    assert_eq!(visible(&duration(almost, Lang::Fr)), "41~min");
    let almost_hour = Duration::from_secs(60 * 60 - 1);
    assert_eq!(visible(&duration(almost_hour, Lang::Fr)), "59~min");
}

#[test]
fn zero_is_distinct_from_under_a_minute() {
    assert_eq!(visible(&duration(Duration::ZERO, Lang::Fr)), "0~min");
    assert_eq!(
        visible(&duration(Duration::from_millis(1), Lang::Fr)),
        "moins de 1~min"
    );
    assert_eq!(
        visible(&duration(Duration::from_secs(59), Lang::En)),
        "less than 1~min"
    );
    assert_eq!(
        visible(&duration(Duration::from_secs(60), Lang::Fr)),
        "1~min"
    );
}

#[test]
fn thousands_of_hours_are_grouped_with_no_break() {
    assert_eq!(
        visible(&duration(minutes(20_000 * 60 + 5), Lang::Fr)),
        "20~000~h~05"
    );
    assert_eq!(
        visible(&duration(minutes(1_234 * 60 + 30), Lang::En)),
        "1,234~h~30"
    );
}

#[test]
fn numbers_use_the_separator_of_the_language() {
    assert_eq!(visible(&number(0, Lang::Fr)), "0");
    assert_eq!(visible(&number(999, Lang::Fr)), "999");
    assert_eq!(visible(&number(1_000, Lang::Fr)), "1~000");
    assert_eq!(visible(&number(1_234_567, Lang::Fr)), "1~234~567");
    assert_eq!(number(1_234_567, Lang::En), "1,234,567");
    assert!(number(12_345, Lang::Fr).contains('\u{00A0}'));
    assert!(!number(12_345, Lang::Fr).contains(' '));
}

#[test]
fn spoken_durations_agree_in_number() {
    let fr = |n| visible(&duration_spoken(minutes(n), Lang::Fr));
    assert_eq!(fr(84), "1~heure 24~minutes");
    assert_eq!(fr(120), "2~heures");
    assert_eq!(fr(121), "2~heures 1~minute");
    assert_eq!(fr(1), "1~minute");
    assert_eq!(fr(0), "0~minute");
    assert_eq!(
        duration_spoken(Duration::from_secs(20), Lang::Fr),
        "moins d’une minute"
    );
    let en = |n| visible(&duration_spoken(minutes(n), Lang::En));
    assert_eq!(en(84), "1~hour 24~minutes");
    assert_eq!(en(0), "0~minutes");
    assert_eq!(en(1), "1~minute");
}

#[test]
fn zero_and_one_are_singular_in_french_only() {
    assert!(Lang::Fr.is_singular(0));
    assert!(Lang::Fr.is_singular(1));
    assert!(!Lang::Fr.is_singular(2));
    assert!(!Lang::En.is_singular(0));
    assert!(Lang::En.is_singular(1));
}

#[test]
fn the_os_language_picks_french_only_for_fr() {
    for tag in ["fr", "fr-FR", "fr_CA", "fr_BE.UTF-8", "FR"] {
        assert_eq!(Lang::from_tag(tag), Lang::Fr, "{tag}");
    }
    for tag in ["en-US", "de-DE", "frr", "", "C"] {
        assert_eq!(Lang::from_tag(tag), Lang::En, "{tag}");
    }
}
