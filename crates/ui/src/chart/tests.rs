use jiff::civil::date;
use tdj_core::format::{Lang, NBSP};

use super::*;

fn day(active: Option<Duration>, today: bool) -> ChartColumn {
    let fr = I18n::new(Lang::Fr);
    ChartColumn {
        label: fr.weekday_short(date(2026, 12, 4)),
        name: fr.date_long(date(2026, 12, 4)),
        active,
        current: today,
        selected: false,
        parts: Vec::new(),
    }
}

fn minutes(m: u64) -> Option<Duration> {
    Some(ONE_MINUTE * m as u32)
}

#[test]
fn the_scale_has_a_floor_of_one_hour() {
    assert_eq!(
        scale(&[day(minutes(1), false), day(None, false)]),
        60 * ONE_MINUTE
    );
    assert_eq!(
        scale(&[day(minutes(280), false), day(minutes(90), true)]),
        280 * ONE_MINUTE
    );
}

#[test]
fn a_played_minute_is_always_visible_and_zero_has_no_bar() {
    let hour = 60 * ONE_MINUTE;
    assert_eq!(bar_height(Duration::ZERO, hour, 140.), 0.);
    assert_eq!(bar_height(ONE_MINUTE, hour, 140.), 3.);
    assert_eq!(bar_height(hour, hour, 140.), 140.);
    assert_eq!(bar_height(hour / 2, hour, 140.), 70.);
}

#[test]
fn values_are_rounded_hours_from_a_day_of_100_hours() {
    assert!(!is_rounded(
        Period::Day,
        &[day(minutes(99 * 60 + 59), false)]
    ));
    assert!(is_rounded(
        Period::Day,
        &[day(minutes(60), false), day(minutes(100 * 60), true)]
    ));
    assert!(!is_rounded(Period::Day, &[day(None, false)]));
    // Les douze mois sont toujours en heures arrondies.
    assert!(is_rounded(Period::Month, &[day(minutes(60), false)]));
}

#[test]
fn a_bar_is_described_with_its_day_and_marks_today() {
    let fr = I18n::new(Lang::Fr);
    let said =
        |d: &ChartColumn, active| column_text(d, Period::Day, active, &fr, true).replace(NBSP, "~");
    assert_eq!(
        said(&day(None, false), 280 * ONE_MINUTE),
        "vendredi 4~décembre~: 4~heures 40~minutes"
    );
    assert_eq!(
        said(&day(None, true), Duration::ZERO),
        "vendredi 4~décembre~: 0~minute (aujourd’hui)"
    );
    let shown = column_text(&day(None, false), Period::Day, 280 * ONE_MINUTE, &fr, false)
        .replace(NBSP, "~");
    assert_eq!(shown, "vendredi 4~décembre~: 4~h~40");
    let en = I18n::new(Lang::En);
    let today = ChartColumn {
        name: en.date_long(date(2026, 12, 4)),
        ..day(None, true)
    };
    assert_eq!(
        column_text(&today, Period::Day, Duration::from_secs(20), &en, true).replace(NBSP, "~"),
        "Friday, December 4: less than a minute (today)"
    );
}

fn part(name: &str, m: u64) -> BarPart {
    BarPart {
        fill: gpui::rgb(0x808080),
        name: name.into(),
        active: ONE_MINUTE * m as u32,
    }
}

/// Lu : le jour et son total, puis chaque morceau.
#[test]
fn a_split_bar_is_read_with_each_game() {
    let fr = I18n::new(Lang::Fr);
    let column = ChartColumn {
        parts: vec![
            part("Astérie", 166),
            part("Rouille & Braise", 85),
            part("Orbite basse", 29),
        ],
        ..day(None, true)
    };
    assert_eq!(
        column_text(&column, Period::Day, ONE_MINUTE * 280, &fr, false).replace(NBSP, "~"),
        "vendredi 4~décembre~: 4~h~40 (aujourd’hui), dont Astérie~: 2~h~46, \
         Rouille & Braise~: 1~h~25 et Orbite basse~: 29~min"
    );
}

/// Un jour d'un seul morceau ne dit pas deux fois son temps.
#[test]
fn a_bar_of_one_part_names_it_once() {
    let fr = I18n::new(Lang::Fr);
    let read = |part: BarPart| {
        let column = ChartColumn {
            parts: vec![part],
            ..day(None, false)
        };
        column_text(&column, Period::Day, ONE_MINUTE * 75, &fr, false).replace(NBSP, "~")
    };
    assert_eq!(
        read(part("Astérie", 75)),
        "vendredi 4~décembre~: 1~h~15, sur Astérie"
    );
    assert_eq!(
        read(part("3 jeux", 75)),
        "vendredi 4~décembre~: 1~h~15, sur 3 jeux"
    );
}

/// Dans la description du graphique, les jours se séparent d'un
/// point-virgule : chacun a déjà ses virgules.
#[test]
fn days_are_told_apart_by_a_semicolon() {
    let fr = [
        "lundi : 1 h, sur Astérie".to_owned(),
        "mardi : 20 min".to_owned(),
    ];
    assert_eq!(
        I18n::new(Lang::Fr).list_semicolon(&fr).replace(NBSP, "~"),
        "lundi : 1 h, sur Astérie~; mardi : 20 min"
    );
    let en = [
        "Monday, November 30: 1 h, on Astérie".to_owned(),
        "Tuesday, December 1: 20 min".to_owned(),
    ];
    assert_eq!(
        I18n::new(Lang::En).list_semicolon(&en),
        "Monday, November 30: 1 h, on Astérie; Tuesday, December 1: 20 min"
    );
}
