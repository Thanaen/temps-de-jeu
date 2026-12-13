//! Les périodes de l'Historique et leur comparaison à la période d'avant
//! (FR-012).
//!
//! Une période passée se compare à toute la période d'avant. La période en
//! cours se compare à la période d'avant arrêtée au même jour et à la même
//! heure : des deux côtés, seul le temps joué avant cet instant compte. La
//! base fait la somme ([`Baseline`] lui dit quoi sommer, [`Previous`] la
//! rend) ; l'écart vient de [`Previous::gap`], et l'interface l'écrit en mots
//! en nommant la période d'avant.

use std::time::Duration;

use jiff::civil::{Date, DateTime};
use jiff::{Span, ToSpan};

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

impl PeriodKind {
    /// La longueur de `n` périodes de ce genre.
    pub fn span(self, n: i64) -> Span {
        match self {
            PeriodKind::Week => (7 * n).days(),
            PeriodKind::Month => n.months(),
            PeriodKind::Year => n.years(),
        }
    }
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
        match kind {
            PeriodKind::Week => Period::week(Week::containing(day, first_weekday)),
            PeriodKind::Month => Period {
                kind,
                first: day.first_of_month(),
                last: day.last_of_month(),
            },
            PeriodKind::Year => Period {
                kind,
                first: day.first_of_year(),
                last: day.last_of_year(),
            },
        }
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
        // Une période commence un premier jour de semaine, de mois ou
        // d'année : reculer d'une période ne tombe jamais sur un jour absent.
        Period {
            kind: self.kind,
            first: self.first.saturating_sub(self.kind.span(1)),
            last: self.first.yesterday().unwrap_or(self.first),
        }
    }

    /// Ce à quoi comparer la période, vue à `now` : `None` tant que rien
    /// n'a été mesuré, ou si la période d'avant n'a pas été suivie dès son
    /// premier jour, car ses jours d'avant le suivi compteraient pour zéro,
    /// alors que zéro veut dire « rien joué ».
    pub fn baseline(self, now: DateTime, tracking_start: Option<DateTime>) -> Option<Baseline> {
        let period = self.previous();
        tracking_start.filter(|start| start.date() <= period.first)?;
        // Même jour, même heure, une période plus tôt ; le 31 devient le
        // dernier jour d'un mois plus court, le 29 février le 28.
        let until = self
            .contains(now.date())
            .then(|| now.saturating_sub(self.kind.span(1)));
        Some(Baseline { period, until })
    }
}

impl Baseline {
    /// La période comparée est en cours : la période d'avant est arrêtée.
    pub fn is_stage(self) -> bool {
        self.until.is_some()
    }
}

/// Le temps de la période d'avant, et ce qui a été sommé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Previous {
    pub baseline: Baseline,
    pub total: Duration,
}

impl Previous {
    /// L'écart de `current`, le temps de la période comparée, avec celle
    /// d'avant.
    pub fn gap(self, current: Duration) -> Option<Gap> {
        Compare::of(current, self.total).map(|compare| Gap {
            compare,
            against: self.baseline,
        })
    }
}

/// Un écart, et la période d'avant qui le nomme à l'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub compare: Compare,
    pub against: Baseline,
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
