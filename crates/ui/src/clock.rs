//! L'horloge de l'interface : la date du jour (FR-054), l'heure murale pour
//! comparer « à ce stade » et l'heure d'une session, toutes dans le fuseau de
//! la machine. Un global GPUI : les tests y posent un instant fixe.

use gpui::Global;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;

enum Source {
    System,
    #[cfg(test)]
    Fixed(Timestamp),
}

pub struct Clock {
    source: Source,
    tz: TimeZone,
}

impl Global for Clock {}

impl Clock {
    pub fn system() -> Clock {
        Clock {
            source: Source::System,
            tz: TimeZone::system(),
        }
    }

    /// Un instant qui ne passe pas, dans le fuseau `tz`.
    #[cfg(test)]
    pub fn fixed(at: Timestamp, tz: TimeZone) -> Clock {
        Clock {
            source: Source::Fixed(at),
            tz,
        }
    }

    /// L'heure murale locale.
    pub fn now(&self) -> DateTime {
        let at = match self.source {
            Source::System => Timestamp::now(),
            #[cfg(test)]
            Source::Fixed(at) => at,
        };
        self.tz.to_datetime(at)
    }

    /// L'heure murale locale d'un instant en millisecondes UTC, `None` hors de
    /// la plage du calendrier.
    pub fn local(&self, ms: i64) -> Option<DateTime> {
        Timestamp::from_millisecond(ms)
            .ok()
            .map(|at| self.tz.to_datetime(at))
    }

    /// La date locale d'un instant en millisecondes UTC.
    pub fn date_of(&self, ms: i64) -> Option<Date> {
        self.local(ms).map(|local| local.date())
    }
}

/// Heure d'horloge : « 20:12 ». Le format 24 heures est celui de l'app faute
/// de lecture du format du système.
pub fn clock_time(at: DateTime) -> String {
    format!("{:02}:{:02}", at.hour(), at.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_follows_the_zone() {
        // Le samedi 5 décembre 2026 à 23 h 30 UTC, il est déjà dimanche à Paris.
        let at: Timestamp = "2026-12-05T23:30:00Z".parse().unwrap();
        let paris = Clock::fixed(at, TimeZone::get("Europe/Paris").unwrap());
        assert_eq!(paris.now().to_string(), "2026-12-06T00:30:00");
        assert_eq!(
            paris.date_of(at.as_millisecond()).unwrap().to_string(),
            "2026-12-06"
        );
        let utc = Clock::fixed(at, TimeZone::UTC);
        assert_eq!(utc.now().date().to_string(), "2026-12-05");
        assert_eq!(clock_time(utc.now()), "23:30");
    }
}
