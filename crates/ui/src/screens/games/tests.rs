use std::time::Duration;

use tdj_core::format::Lang;

use super::*;

#[test]
fn time_before_tracking_is_written_in_whole_hours() {
    let i18n = I18n::new(Lang::Fr);
    let minutes = |m: u64| Duration::from_secs(m * 60);
    let text = |m: u64| Before::of(minutes(m)).text(&i18n);
    assert_eq!(text(118 * 60 + 20), "118\u{a0}h");
    assert_eq!(text(90), "2\u{a0}h");
    assert_eq!(text(1_200 * 60), "1\u{a0}200\u{a0}h");
    // Sous une heure, la durée entière : « 0 h » ne dirait rien.
    assert_eq!(text(41), "41\u{a0}min");
}
