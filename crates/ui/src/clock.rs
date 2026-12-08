//! L'heure locale de la machine, telle que l'accueil la lit : la date du jour
//! (FR-054), l'heure murale pour comparer à ce stade, l'heure d'une session.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

/// Un instant vu dans le fuseau de la machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalNow {
    pub date: Date,
    /// Heure murale locale en millisecondes, comme si le décalage local était
    /// UTC : de quoi comparer avec `started_at + utc_offset_min` d'une session.
    pub wall_ms: i64,
}

impl LocalNow {
    pub fn of(at: Timestamp, tz: &TimeZone) -> LocalNow {
        let offset = tz.to_offset(at).seconds();
        LocalNow {
            date: tz.to_datetime(at).date(),
            wall_ms: at.as_millisecond() + i64::from(offset) * 1_000,
        }
    }

    pub fn now() -> LocalNow {
        LocalNow::of(Timestamp::now(), &TimeZone::system())
    }
}

/// Heure d'horloge d'un instant en millisecondes UTC : « 20:12 ». Le format 24
/// heures est celui de l'app faute de lecture du format du système.
pub fn clock_time(ms: i64) -> String {
    match Timestamp::from_millisecond(ms) {
        Ok(at) => {
            let time = TimeZone::system().to_datetime(at).time();
            format!("{:02}:{:02}", time.hour(), time.minute())
        }
        Err(_) => String::from("--:--"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_now_follows_the_zone() {
        // Le samedi 5 décembre 2026 à 23 h 30 UTC, il est déjà dimanche à Paris.
        let at: Timestamp = "2026-12-05T23:30:00Z".parse().unwrap();
        let paris = TimeZone::get("Europe/Paris").unwrap();
        let now = LocalNow::of(at, &paris);
        assert_eq!(now.date.to_string(), "2026-12-06");
        assert_eq!(now.wall_ms, at.as_millisecond() + 3_600_000);
        let utc = LocalNow::of(at, &TimeZone::UTC);
        assert_eq!(utc.date.to_string(), "2026-12-05");
        assert_eq!(utc.wall_ms, at.as_millisecond());
    }
}
