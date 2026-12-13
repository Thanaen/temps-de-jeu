//! Les périodes de l'Historique et leur comparaison à la période d'avant
//! (FR-012).
//!
//! Une période passée se compare à toute la période d'avant. La période en
//! cours se compare à la période d'avant arrêtée au même jour et à la même
//! heure : des deux côtés, seul le temps joué avant cet instant compte. La
//! base fait la somme ([`Baseline`] lui dit quoi sommer) ; l'écart en mots
//! vient de [`Compare`].

use std::time::Duration;

use jiff::ToSpan;
use jiff::civil::{Date, DateTime};

use crate::platform::Weekday;
use crate::week::Week;

/// En dessous, deux périodes ont « autant » de temps (design-system.md,
/// section 5).
const SAME_BELOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodKind {
    Week,
    Month,
    Year,
}

/// Une semaine, un mois ou une année du calendrier local.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub kind: PeriodKind,
    pub first: Date,
    pub last: Date,
}

/// Ce à quoi une période se compare : la période d'avant, entière, ou arrêtée
/// à `until` (heure murale locale) si la période comparée est en cours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Baseline {
    pub period: Period,
    pub until: Option<DateTime>,
}

impl Period {
    /// La période de genre `kind` qui contient `day`. `first_weekday` ne
    /// sert qu'aux semaines.
    pub fn containing(kind: PeriodKind, day: Date, first_weekday: Weekday) -> Period {
        let (first, last) = match kind {
            PeriodKind::Week => return Period::week(Week::containing(day, first_weekday)),
            PeriodKind::Month => (day.first_of_month(), day.last_of_month()),
            PeriodKind::Year => (day.first_of_year(), day.last_of_year()),
        };
        Period { kind, first, last }
    }

    pub fn week(week: Week) -> Period {
        Period {
            kind: PeriodKind::Week,
            first: week.first(),
            last: week.last(),
        }
    }

    pub fn contains(self, day: Date) -> bool {
        self.first <= day && day <= self.last
    }

    /// La période juste avant, du même genre.
    pub fn previous(self) -> Period {
        let first = match self.kind {
            PeriodKind::Week => self.first.saturating_sub(7.days()),
            PeriodKind::Month => self.first.saturating_sub(1.month()),
            PeriodKind::Year => self.first.saturating_sub(1.year()),
        };
        let last = match self.kind {
            PeriodKind::Week => first.saturating_add(6.days()),
            PeriodKind::Month => first.last_of_month(),
            PeriodKind::Year => first.last_of_year(),
        };
        Period {
            kind: self.kind,
            first,
            last,
        }
    }

    /// Ce à quoi comparer la période, vue à `now` : `None` si la période
    /// d'avant n'a pas été suivie dès son premier jour, car ses jours d'avant
    /// le suivi compteraient pour zéro, alors que zéro veut dire « rien joué ».
    pub fn baseline(self, now: DateTime, tracking_start: Option<DateTime>) -> Option<Baseline> {
        let period = self.previous();
        tracking_start.filter(|start| start.date() <= period.first)?;
        // Même jour, même heure, une période plus tôt ; le 31 devient le
        // dernier jour d'un mois plus court, le 29 février le 28.
        let until = self.contains(now.date()).then(|| match self.kind {
            PeriodKind::Week => now.saturating_sub(7.days()),
            PeriodKind::Month => now.saturating_sub(1.month()),
            PeriodKind::Year => now.saturating_sub(1.year()),
        });
        Some(Baseline { period, until })
    }
}

/// L'écart d'une période avec celle d'avant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    Same,
    More(Duration),
    Less(Duration),
}

impl Compare {
    /// Rien à dire quand les deux périodes sont à zéro ; « autant » sous une
    /// minute d'écart.
    pub fn of(current: Duration, previous: Duration) -> Option<Compare> {
        if current.is_zero() && previous.is_zero() {
            None
        } else if current.abs_diff(previous) < SAME_BELOW {
            Some(Compare::Same)
        } else if current > previous {
            Some(Compare::More(current - previous))
        } else {
            Some(Compare::Less(previous - current))
        }
    }
}
