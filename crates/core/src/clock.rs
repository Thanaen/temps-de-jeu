//! Horloge injectable (T012, research.md R14).
//!
//! Deux lectures, qu'on ne mélange pas : l'heure murale place une session
//! dans le calendrier, l'horloge monotone mesure les durées. Si l'heure
//! murale recule (changement manuel, synchronisation), les durées restent
//! justes (data-model.md, `session`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Instant en millisecondes UTC depuis l'époque Unix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(pub i64);

impl Timestamp {
    pub fn as_millis(self) -> i64 {
        self.0
    }
}

/// Point d'une horloge monotone, sans rapport avec le calendrier. Seules
/// les différences entre deux lectures ont un sens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Monotonic(pub Duration);

impl Monotonic {
    /// Durée écoulée depuis `earlier`, nulle si `earlier` est plus tard.
    pub fn since(self, earlier: Monotonic) -> Duration {
        self.0.saturating_sub(earlier.0)
    }
}

pub trait Clock {
    /// Heure murale.
    fn now(&self) -> Timestamp;
    /// Horloge monotone.
    fn monotonic(&self) -> Monotonic;
}

/// Horloge du système.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock {
    origin: std::time::Instant,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock {
            origin: std::time::Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        SystemClock::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO);
        Timestamp(i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX))
    }

    fn monotonic(&self) -> Monotonic {
        Monotonic(self.origin.elapsed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_clock_moves_forward() {
        let clock = SystemClock::new();
        let (a, wall) = (clock.monotonic(), clock.now());
        let b = clock.monotonic();
        assert!(b >= a);
        // Après 2020, avant 2100 : l'unité est bien la milliseconde.
        assert!((1_577_836_800_000..4_102_444_800_000).contains(&wall.0));
    }

    #[test]
    fn since_never_goes_negative() {
        let early = Monotonic(Duration::from_secs(5));
        let late = Monotonic(Duration::from_secs(8));
        assert_eq!(late.since(early), Duration::from_secs(3));
        assert_eq!(early.since(late), Duration::ZERO);
    }
}
