//! La semaine du calendrier, selon le premier jour que donne l'OS (FR-054).
//!
//! Une semaine est un jour de départ et sept jours de suite. Les dates sont
//! celles du calendrier local, écrites `AAAA-MM-JJ` comme `session.local_date`.

use jiff::Span;
use jiff::civil::{Date, Weekday as CivilWeekday};

use crate::platform::Weekday;

/// Sept jours de suite, du premier jour de la semaine au dernier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Week {
    first: Date,
}

impl Week {
    /// La semaine qui contient `day`.
    pub fn containing(day: Date, first_weekday: Weekday) -> Week {
        let back = day.weekday().since(civil(first_weekday));
        Week {
            first: shift(day, -i64::from(back)),
        }
    }

    pub fn first(self) -> Date {
        self.first
    }

    pub fn last(self) -> Date {
        shift(self.first, 6)
    }

    /// Les sept jours, dans l'ordre.
    pub fn days(self) -> [Date; 7] {
        std::array::from_fn(|i| shift(self.first, i as i64))
    }

    /// La même semaine, `n` semaines plus tôt.
    pub fn weeks_before(self, n: i64) -> Week {
        Week {
            first: shift(self.first, -7 * n),
        }
    }
}

/// Date comme la base l'écrit : `2026-12-05`.
pub fn key(day: Date) -> String {
    day.to_string()
}

fn shift(day: Date, days: i64) -> Date {
    // Hors de la plage du calendrier (an 9999), on garde le jour : un
    // affichage faux d'un jour vaut mieux qu'un plantage.
    day.checked_add(Span::new().days(days)).unwrap_or(day)
}

fn civil(weekday: Weekday) -> CivilWeekday {
    match weekday {
        Weekday::Monday => CivilWeekday::Monday,
        Weekday::Tuesday => CivilWeekday::Tuesday,
        Weekday::Wednesday => CivilWeekday::Wednesday,
        Weekday::Thursday => CivilWeekday::Thursday,
        Weekday::Friday => CivilWeekday::Friday,
        Weekday::Saturday => CivilWeekday::Saturday,
        Weekday::Sunday => CivilWeekday::Sunday,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn a_week_starts_on_the_day_the_os_gives() {
        // Le samedi 5 décembre 2026.
        let saturday = date(2026, 12, 5);
        let monday = Week::containing(saturday, Weekday::Monday);
        assert_eq!(key(monday.first()), "2026-11-30");
        assert_eq!(key(monday.last()), "2026-12-06");
        let sunday = Week::containing(saturday, Weekday::Sunday);
        assert_eq!(key(sunday.first()), "2026-11-29");
        assert_eq!(key(sunday.last()), "2026-12-05");
        let saturday_first = Week::containing(saturday, Weekday::Saturday);
        assert_eq!(key(saturday_first.first()), "2026-12-05");
    }

    #[test]
    fn the_first_day_is_its_own_week_start() {
        let monday = date(2026, 11, 30);
        assert_eq!(Week::containing(monday, Weekday::Monday).first(), monday);
        let sunday = date(2026, 12, 6);
        assert_eq!(Week::containing(sunday, Weekday::Monday).first(), monday);
    }

    #[test]
    fn weeks_cross_months_and_years() {
        let week = Week::containing(date(2027, 1, 1), Weekday::Monday);
        assert_eq!(key(week.first()), "2026-12-28");
        assert_eq!(key(week.last()), "2027-01-03");
        assert_eq!(week.days()[4], date(2027, 1, 1));
        assert_eq!(key(week.weeks_before(1).first()), "2026-12-21");
    }
}
