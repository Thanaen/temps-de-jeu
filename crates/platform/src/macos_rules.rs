//! Règles des adaptateurs macOS qui ne dépendent pas du système : elles se
//! testent sur les trois OS.

use tdj_core::clock::Timestamp;
use tdj_core::platform::Weekday;

/// Heure de la dernière action d'après les secondes d'inactivité que donne
/// `CGEventSourceSecondsSinceLastEventType`. Elle tremble d'un appel à
/// l'autre : le suivi en tient compte (`tracker::ACTION_JITTER`). `None` pour
/// une valeur absurde : négative, infinie, ou antérieure à 1970.
pub(crate) fn last_input_at(now: Timestamp, idle_seconds: f64) -> Option<Timestamp> {
    let idle_ms = idle_seconds * 1000.0;
    if !(0.0..=now.0 as f64).contains(&idle_ms) {
        return None;
    }
    Some(Timestamp(now.0 - idle_ms as i64))
}

/// `NSCalendar.firstWeekday` : 1 pour dimanche, 2 pour lundi … 7 pour
/// samedi ; lundi à défaut (FR-054).
pub(crate) fn first_weekday(value: usize) -> Weekday {
    match value {
        1 => Weekday::Sunday,
        3 => Weekday::Tuesday,
        4 => Weekday::Wednesday,
        5 => Weekday::Thursday,
        6 => Weekday::Friday,
        7 => Weekday::Saturday,
        _ => Weekday::Monday,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_input_from_idle_seconds() {
        let now = Timestamp(1_000_000);
        assert_eq!(last_input_at(now, 2.5), Some(Timestamp(997_500)));
        assert_eq!(last_input_at(now, 0.0), Some(now));
        assert_eq!(last_input_at(now, -1.0), None);
        assert_eq!(last_input_at(now, f64::NAN), None);
        assert_eq!(last_input_at(now, f64::INFINITY), None);
        assert_eq!(last_input_at(now, 1000.0), Some(Timestamp(0)));
        assert_eq!(last_input_at(now, 1e300), None);
    }

    #[test]
    fn first_day_of_the_week() {
        assert_eq!(first_weekday(1), Weekday::Sunday);
        assert_eq!(first_weekday(2), Weekday::Monday);
        assert_eq!(first_weekday(7), Weekday::Saturday);
        assert_eq!(first_weekday(0), Weekday::Monday);
    }
}
