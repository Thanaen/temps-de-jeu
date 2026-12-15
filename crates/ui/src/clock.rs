//! L'horloge de l'interface : la date du jour (FR-054), l'heure murale pour
//! comparer « à ce stade » et l'heure d'une session, toutes dans le fuseau de
//! la machine. Un global GPUI : les tests y posent un instant fixe.

use std::time::Duration;

use gpui::Global;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

enum Source {
    System,
    #[cfg(test)]
    Fixed(Timestamp),
    /// Part de `at` et avance avec l'horloge simulée des tests.
    #[cfg(test)]
    Following {
        at: Timestamp,
        since: std::time::Instant,
        executor: gpui::BackgroundExecutor,
    },
}

/// Le temps jusqu'à la prochaine minute pleine de l'horloge locale, au moins
/// une milliseconde pour ne pas tourner à vide si le réveil arrive en avance.
/// Un réveil par minute rattrape aussi une mise en veille : un minuteur
/// arrêté pendant la veille ne retarde qu'une minute.
pub fn until_next_minute(now: DateTime) -> Duration {
    let into_minute = Duration::new(now.second() as u64, now.subsec_nanosecond() as u32);
    (Duration::from_secs(60) - into_minute).max(Duration::from_millis(1))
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

    /// Un instant qui part de `at` et avance avec l'horloge de l'exécuteur
    /// des tests, comme celle des minuteurs.
    #[cfg(test)]
    pub fn following(at: Timestamp, tz: TimeZone, executor: gpui::BackgroundExecutor) -> Clock {
        Clock {
            source: Source::Following {
                at,
                since: executor.now(),
                executor,
            },
            tz,
        }
    }

    /// L'instant présent.
    pub fn timestamp(&self) -> Timestamp {
        match &self.source {
            Source::System => Timestamp::now(),
            #[cfg(test)]
            Source::Fixed(at) => *at,
            #[cfg(test)]
            Source::Following {
                at,
                since,
                executor,
            } => {
                let elapsed = executor.now().duration_since(*since);
                *at + jiff::SignedDuration::try_from(elapsed).expect("durée de test")
            }
        }
    }

    /// L'instant présent, dans le fuseau local.
    pub fn zoned(&self) -> ZonedDateTime {
        self.timestamp().to_zoned_datetime(self.tz.clone())
    }

    /// L'heure murale locale.
    pub fn now(&self) -> DateTime {
        self.tz.to_datetime(self.timestamp())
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
    }
}
