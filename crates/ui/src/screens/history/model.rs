//! Ce que l'Historique affiche, calculé avant le dessin.
//!
//! L'état de l'écran tient en deux valeurs : la vue (Semaine, Mois, Année) et
//! le jour choisi. La période montrée est celle de la vue qui contient ce
//! jour ; changer de vue garde le jour, et les flèches le déplacent d'une
//! période, ramené entre le début du suivi et aujourd'hui.
//!
//! Deux sources, comme l'accueil : la période et les sessions du jour lues
//! dans la base, relues à `data_changed`, et l'état en direct de l'agent.
//! Entre deux écritures de l'agent, la base retarde sur la session en cours :
//! [`HistoryView`] ajoute l'avance du direct au jour où la session en cours
//! compte, au total de la période, au jeu en cours et à la session en cours,
//! pour que les totaux se recoupent (DESIGN.md, règle 16). Une session compte
//! pour le jour où elle a commencé (FR-054) : passé minuit, celle d'hier soir
//! fait avancer hier, pas aujourd'hui.

use std::time::Duration;

use jiff::civil::{Date, DateTime, date};
use tdj_core::model::GameId;
use tdj_core::platform::Weekday;
use tdj_core::stats::{Gap, Period, PeriodKind};
use tdj_store::{DaySession, GameTotal, HistoryPeriod, OpenSession};

use tdj_core::protocol::CurrentSession;

use crate::feed::LiveNow;

/// Ce que montre l'écran : le segmenté, dans son ordre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Week,
    Month,
    Year,
}

impl View {
    pub const ALL: [View; 3] = [View::Week, View::Month, View::Year];

    pub fn kind(self) -> PeriodKind {
        match self {
            View::Week => PeriodKind::Week,
            View::Month => PeriodKind::Month,
            View::Year => PeriodKind::Year,
        }
    }

    /// La période de la vue qui contient `day`.
    pub fn period(self, day: Date, first_weekday: Weekday) -> Period {
        Period::containing(self.kind(), day, first_weekday)
    }

    /// Le même jour, `by` périodes plus tôt ou plus tard ; le 31 devient le
    /// dernier jour d'un mois plus court.
    fn shift(self, day: Date, by: i64) -> Date {
        day.saturating_add(self.kind().span(by))
    }
}

/// Les jours qu'on peut choisir : du début du suivi à aujourd'hui.
/// Aujourd'hui se choisit toujours, même avant la première session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub first: Date,
    pub today: Date,
}

impl Range {
    pub fn new(tracking_start: Option<DateTime>, today: Date) -> Range {
        let first = tracking_start.map_or(today, |start| start.date().min(today));
        Range { first, today }
    }

    pub fn contains(self, day: Date) -> bool {
        self.first <= day && day <= self.today
    }

    fn clamp(self, day: Date) -> Date {
        day.clamp(self.first, self.today)
    }
}

/// Le jour choisi dans la période voisine (`by` vaut -1 ou 1), ou `None`
/// quand la flèche est désactivée : rien avant le début du suivi, rien après
/// la période en cours.
pub fn neighbor(
    view: View,
    day: Date,
    by: i64,
    range: Range,
    first_weekday: Weekday,
) -> Option<Date> {
    let period = view.period(day, first_weekday);
    let open = if by < 0 {
        range.first < period.first
    } else {
        range.today > period.last
    };
    open.then(|| range.clamp(view.shift(day, by)))
}

/// Un jour de la semaine ou du mois, ou un mois de l'année.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Le jour, ou le premier jour du mois.
    pub date: Date,
    /// `None` : à venir, ou d'avant le début du suivi (DESIGN.md, règle 14).
    pub active: Option<Duration>,
    /// Aujourd'hui, ou le mois en cours.
    pub current: bool,
    pub selected: bool,
}

/// Une session du jour choisi, avec l'avance du direct si c'est celle que
/// l'agent mesure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row<'a> {
    pub session: &'a DaySession,
    pub active: Duration,
    /// « – en cours » : seulement la session que l'agent mesure, pas une
    /// session restée ouverte quand l'agent ne répond plus.
    pub ongoing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryView<'a> {
    pub total: Duration,
    /// Les jours de la semaine ou du mois, les douze mois de l'année.
    pub slots: Vec<Slot>,
    pub selected_total: Duration,
    pub rows: Vec<Row<'a>>,
    /// Les jeux de la période, du plus joué au moins joué.
    pub games: Vec<GameTotal>,
    /// L'écart avec la période d'avant (FR-012), avance du direct comprise.
    pub compare: Option<Gap>,
}

/// Ce que le direct ajoute à un jour depuis le dernier point de contrôle
/// (FR-054), et le jeu à qui le compter quand on le sait.
struct Ahead<'a> {
    day: Date,
    by: Duration,
    game: Option<Credit<'a>>,
}

#[derive(Clone, Copy)]
enum Credit<'a> {
    /// La session en cours : sa ligne avance aussi, et son jeu entre dans la
    /// liste s'il n'y est pas encore.
    Current(&'a CurrentSession),
    /// Une autre session ouverte : sa ligne avance, et son jeu s'il est déjà
    /// dans la liste.
    Open(&'a OpenSession),
}

impl Credit<'_> {
    fn game(self) -> GameId {
        match self {
            Credit::Current(current) => current.game_id,
            Credit::Open(open) => open.game,
        }
    }

    fn session(self) -> i64 {
        match self {
            Credit::Current(current) => current.session_started_at,
            Credit::Open(open) => open.started_at.as_millisecond(),
        }
    }
}

impl<'a> Ahead<'a> {
    /// Les avances qui comptent dans `period` : le total du jour de l'agent
    /// pour aujourd'hui, et la session en cours si elle compte pour un autre
    /// jour. Le total du jour ne compte que les sessions d'aujourd'hui : les
    /// deux ne se recouvrent pas.
    fn of(period: &'a HistoryPeriod, live: Option<&'a LiveNow>, today: Date) -> Vec<Ahead<'a>> {
        let Some(live) = live else {
            return Vec::new();
        };
        let current = live.current.as_ref();
        let current_today = current.filter(|_| live.session_started_on == Some(today));
        let mut aheads = Vec::new();
        if live.on == Some(today) {
            let by = Duration::from_millis(live.today_active_ms.max(0) as u64)
                .saturating_sub(day_total(period, today));
            // Le total compte aussi les autres jeux ouverts aujourd'hui : il
            // va à la session en cours si elle en est, sinon à la seule
            // autre session ouverte du jour.
            let game = match current_today {
                Some(current) => Some(Credit::Current(current)),
                None => only(
                    period
                        .open
                        .iter()
                        .filter(|o| o.date == today && !is(current, o)),
                )
                .map(Credit::Open),
            };
            aheads.push(Ahead {
                day: today,
                by,
                game,
            });
        }
        // Commencée un autre jour (passé minuit), ou message de l'agent d'un
        // autre jour : ce qu'elle a mesuré depuis son dernier point de
        // contrôle.
        if let Some(current) = current
            && !(live.on == Some(today) && current_today.is_some())
            && let Some(open) = period.open.iter().find(|o| is(Some(current), o))
        {
            aheads.push(Ahead {
                day: open.date,
                by: Duration::from_millis(current.active_ms.max(0) as u64)
                    .saturating_sub(open.active),
                game: Some(Credit::Current(current)),
            });
        }
        aheads.retain(|a| period.first <= a.day && a.day <= period.last);
        aheads
    }

    /// Ce qu'elles ajoutent aux jours de `first` à `last`.
    fn within(aheads: &[Self], first: Date, last: Date) -> Duration {
        aheads
            .iter()
            .filter(|a| (first..=last).contains(&a.day))
            .map(|a| a.by)
            .sum()
    }

    /// Ce qu'elles ajoutent à la session ouverte qui a commencé à
    /// `started_at` (en millisecondes).
    fn of_session(aheads: &[Self], started_at: i64) -> Duration {
        aheads
            .iter()
            .filter(|a| a.game.is_some_and(|g| g.session() == started_at))
            .map(|a| a.by)
            .sum()
    }
}

/// La session ouverte que désigne l'état en direct.
fn is(current: Option<&CurrentSession>, open: &OpenSession) -> bool {
    current.is_some_and(|c| open.started_at.as_millisecond() == c.session_started_at)
}

/// Le seul élément de `items`, s'il n'y en a qu'un.
fn only<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

fn day_total(period: &HistoryPeriod, date: Date) -> Duration {
    period
        .days
        .iter()
        .find(|d| d.date == date)
        .map_or(Duration::ZERO, |d| d.active)
}

impl<'a> HistoryView<'a> {
    /// `period` est la période de `view` qui contient `selected`, avec les
    /// sessions de ce jour.
    pub fn compose(
        period: &'a HistoryPeriod,
        live: Option<&'a LiveNow>,
        view: View,
        selected: Date,
        today: Date,
    ) -> HistoryView<'a> {
        let range = Range::new(period.tracking_start, today);
        let aheads = Ahead::of(period, live, today);
        let by = Ahead::within(&aheads, period.first, period.last);
        let played = |date: Date| day_total(period, date) + Ahead::within(&aheads, date, date);
        let slots = match view {
            View::Week | View::Month => days(period.first, period.last)
                .map(|date| Slot {
                    date,
                    active: range.contains(date).then(|| played(date)),
                    current: date == today,
                    selected: date == selected,
                })
                .collect(),
            View::Year => (1..=12)
                .map(|month| {
                    let first = date(period.first.year(), month, 1);
                    let last = first.last_of_month();
                    let measured = first <= range.today && range.first <= last;
                    let stored: Duration = period
                        .days
                        .iter()
                        .filter(|d| d.date >= first && d.date <= last)
                        .map(|d| d.active)
                        .sum();
                    Slot {
                        date: first,
                        active: measured.then(|| stored + Ahead::within(&aheads, first, last)),
                        current: first <= today && today <= last,
                        selected: false,
                    }
                })
                .collect(),
        };
        let measuring = live.and_then(|live| live.current.as_ref());
        let rows: Vec<Row<'a>> = period
            .sessions
            .iter()
            .map(|session| {
                let ongoing = session.is_open
                    && measuring.is_some_and(|c| {
                        session.started_at.as_millisecond() == c.session_started_at
                    });
                let extra = if session.is_open {
                    Ahead::of_session(&aheads, session.started_at.as_millisecond())
                } else {
                    Duration::ZERO
                };
                Row {
                    session,
                    active: session.active + extra,
                    ongoing,
                }
            })
            .collect();
        let total = period.total() + by;
        HistoryView {
            total,
            compare: period.previous.and_then(|previous| previous.gap(total)),
            selected_total: if (period.first..=period.last).contains(&selected) {
                played(selected)
            } else {
                Duration::ZERO
            },
            slots,
            rows,
            games: credit(&aheads, &period.games),
        }
    }

    /// La plus grosse journée mesurée, pour les teintes du calendrier.
    pub fn peak(&self) -> Duration {
        self.slots
            .iter()
            .filter_map(|s| s.active)
            .max()
            .unwrap_or(Duration::ZERO)
    }
}

/// Les jeux avec le temps du direct en plus, reclassés.
fn credit(aheads: &[Ahead<'_>], games: &[GameTotal]) -> Vec<GameTotal> {
    let mut games = games.to_vec();
    let mut changed = false;
    for ahead in aheads.iter().filter(|a| !a.by.is_zero()) {
        let Some(credit) = ahead.game else { continue };
        match (games.iter_mut().find(|g| g.id == credit.game()), credit) {
            (Some(game), _) => game.active += ahead.by,
            (None, Credit::Current(current)) => games.push(GameTotal {
                id: current.game_id,
                name: current.name.clone(),
                active: ahead.by,
            }),
            (None, Credit::Open(_)) => continue,
        }
        changed = true;
    }
    if changed {
        GameTotal::rank(&mut games);
    }
    games
}

/// Les jours de `first` à `last` compris.
fn days(first: Date, last: Date) -> impl Iterator<Item = Date> {
    std::iter::successors(Some(first), move |day| {
        day.tomorrow().ok().filter(|next| *next <= last)
    })
}

/// La teinte d'un jour du calendrier, de 0 (case creuse) à 4 : quatre
/// paliers égaux jusqu'à la plus grosse journée du mois, avec une échelle
/// d'au moins 2 h (design-system.md, « Calendrier »).
pub fn heat(active: Duration, peak: Duration) -> usize {
    crate::theme::heat_level(active.as_secs_f32() / 60., peak.as_secs_f32() / 60.)
}
