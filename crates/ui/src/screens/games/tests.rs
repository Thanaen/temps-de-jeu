use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tdj_core::format::Lang;

use super::*;

#[test]
fn time_before_tracking_is_written_in_whole_hours() {
    let i18n = I18n::new(Lang::Fr);
    let minutes = |m: u64| Duration::from_secs(m * 60);
    assert_eq!(before_text(minutes(118 * 60 + 20), &i18n), "118\u{a0}h");
    assert_eq!(before_text(minutes(90), &i18n), "2\u{a0}h");
    assert_eq!(before_text(minutes(1_200 * 60), &i18n), "1\u{a0}200\u{a0}h");
    // Sous une heure, la durée entière : « 0 h » ne dirait rien.
    assert_eq!(before_text(minutes(41), &i18n), "41\u{a0}min");
}

#[test]
fn the_screen_wakes_just_after_midnight() {
    let at: Timestamp = "2026-12-05T23:59:30Z".parse().unwrap();
    let clock = Clock::fixed(at, TimeZone::UTC);
    assert_eq!(until_next_day(&clock), Duration::from_secs(31));
}
