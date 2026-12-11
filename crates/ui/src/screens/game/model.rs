//! Ce que la fiche d'un jeu affiche, calculé avant le dessin.
//!
//! Deux sources, comme l'accueil : la fiche lue dans la base
//! ([`GameDetail`], relue à `data_changed`) et l'état en direct de l'agent.
//! Entre deux points de contrôle, la base retarde sur la session en cours :
//! [`SheetView`] ajoute l'avance du direct à la session, au temps de jeu et
//! au jour où elle a commencé (FR-054), pour que la fiche, le bandeau et
//! l'accueil se recoupent (DESIGN.md, règle 16).

use std::time::Duration;

use jiff::civil::Date;
use tdj_core::platform::Weekday;
use tdj_core::week::Week;
use tdj_store::GameDetail;

use crate::chart::ChartColumn;
use crate::feed::LiveNow;
use crate::i18n::{I18n, Template};

/// Le graphique de la fiche montre les huit dernières semaines.
pub const WEEK_SLOTS: usize = 8;

/// Sessions montrées avant « Les 31 sessions ».
pub const SHOWN_SESSIONS: usize = 5;

/// Sessions ajoutées à chaque dépliage : la liste n'est pas virtualisée et
/// se redessine à chaque seconde de jeu, elle grandit par pages.
pub const SESSION_PAGE: usize = 50;

/// Ce que dit le bouton sous la liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expand {
    /// « Les 31 sessions » : la suite tient en une page.
    All(usize),
    /// « 50 sessions de plus ».
    More(usize),
    /// « Réduire la liste ».
    Collapse,
}

/// Le bouton sous une liste de `total` sessions dont `shown` sont montrées ;
/// `None` quand la liste tient sans lui.
pub fn expand(total: usize, shown: usize) -> Option<Expand> {
    if total <= SHOWN_SESSIONS {
        None
    } else if shown >= total {
        Some(Expand::Collapse)
    } else if total - shown <= SESSION_PAGE {
        Some(Expand::All(total))
    } else {
        Some(Expand::More(SESSION_PAGE))
    }
}

/// La session en cours du jeu, et l'avance du direct sur la base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ahead {
    /// Son rang dans `sessions`.
    pub index: usize,
    pub by: Duration,
    /// Le jour où elle a commencé, qui reçoit l'avance (FR-054). C'est sa
    /// date locale : l'heure murale de début est prise au fuseau de la
    /// session, comme `local_date`.
    pub day: Date,
}

/// La fiche telle qu'elle s'affiche : la base, plus l'avance de la session
/// en cours. La fiche lue n'est pas copiée à chaque seconde.
pub struct SheetView<'a> {
    pub detail: &'a GameDetail,
    pub ahead: Option<Ahead>,
}

impl<'a> SheetView<'a> {
    /// L'avance ne vaut que pour la session en cours du jeu affiché, déjà
    /// dans la base : rien si le jeu en cours est un autre.
    pub fn new(detail: &'a GameDetail, live: Option<&LiveNow>) -> SheetView<'a> {
        let ahead = live
            .and_then(|live| live.current.as_ref())
            .filter(|current| current.game_id == detail.id)
            .and_then(|current| {
                // Deux sessions du jeu peuvent être ouvertes à la fois (un jeu
                // fusionné et le sien) : celle du direct n'est pas forcément
                // la plus récente.
                let index = detail.sessions.iter().position(|session| {
                    session.is_open
                        && session.started_at.as_millisecond() == current.session_started_at
                })?;
                let open = &detail.sessions[index];
                Some(Ahead {
                    index,
                    by: Duration::from_millis(current.active_ms.max(0) as u64)
                        .saturating_sub(open.active),
                    day: open.started.date(),
                })
            });
        SheetView { detail, ahead }
    }

    /// La session de rang `index` est celle que l'agent mesure en ce
    /// moment. Une session restée ouverte quand l'agent ne répond plus
    /// n'est pas « en cours ».
    pub fn is_ongoing(&self, index: usize) -> bool {
        self.ahead.is_some_and(|a| a.index == index)
    }

    fn by(&self) -> Duration {
        self.ahead.map_or(Duration::ZERO, |a| a.by)
    }

    pub fn active(&self) -> Duration {
        self.detail.active + self.by()
    }

    /// Le jeu est resté ouvert au moins le temps où il a été joué.
    pub fn launched(&self) -> Duration {
        self.detail.launched + self.by()
    }

    pub fn average(&self) -> Option<Duration> {
        let count = u32::try_from(self.detail.sessions.len())
            .ok()
            .filter(|n| *n > 0)?;
        Some(self.active() / count)
    }

    /// Temps actif de la session de rang `index` (0 : la plus récente).
    pub fn session_active(&self, index: usize) -> Duration {
        let stored = self.detail.sessions[index].active;
        if self.is_ongoing(index) {
            stored + self.by()
        } else {
            stored
        }
    }

    /// Temps actif des jours de `from` à `to` compris.
    fn played(&self, from: Date, to: Date) -> Duration {
        let stored: Duration = self
            .detail
            .days
            .iter()
            .filter(|d| d.date >= from && d.date <= to)
            .map(|d| d.active)
            .sum();
        match self.ahead {
            Some(a) if a.day >= from && a.day <= to => stored + a.by,
            _ => stored,
        }
    }
}

/// La ligne sous le nom : « Steam · suivi depuis le 12 oct. 2026 · dernière
/// session aujourd'hui », ou « Steam · une session, hier ».
pub fn meta(view: &SheetView<'_>, today: Date, i18n: &I18n) -> Vec<String> {
    let detail = view.detail;
    let mut parts = Vec::new();
    if !detail.launchers.is_empty() {
        let names: Vec<_> = detail.launchers.iter().map(|l| l.display_name()).collect();
        parts.push(names.join(", "));
    }
    let (Some(first), Some(last)) = (detail.first_session(), detail.last_session()) else {
        return parts;
    };
    let when = i18n.day_phrase(last.started.date(), today);
    if detail.sessions.len() == 1 {
        parts.push(i18n.template(Template::GameOneSession { when: &when }));
    } else {
        let first = first.started.date();
        let date = i18n.template(Template::DateWithYear {
            date: &i18n.date_short(first),
            year: &first.year().to_string(),
        });
        parts.push(i18n.template(Template::GameSince { date: &date }));
        parts.push(i18n.template(Template::GameLast { when: &when }));
    }
    parts
}

/// Les huit dernières semaines, remplies par la droite : celles d'avant la
/// première session n'ont ni barre ni nom (design-system.md, « Barres »). Le
/// nom d'une semaine est son premier jour ; le mois n'est écrit qu'à la
/// première colonne et quand il change.
pub fn week_columns(
    view: &SheetView<'_>,
    today: Date,
    first_weekday: Weekday,
    i18n: &I18n,
) -> Vec<ChartColumn> {
    let current = Week::containing(today, first_weekday);
    let start = view
        .detail
        .days
        .first()
        .map(|d| Week::containing(d.date, first_weekday).first());
    let mut previous_month = None;
    (0..WEEK_SLOTS as i64)
        .rev()
        .map(|back| {
            let week = current.weeks_before(back);
            let first = week.first();
            if start.is_none_or(|start| first < start) {
                return ChartColumn {
                    label: String::new(),
                    name: String::new(),
                    active: None,
                    current: false,
                };
            }
            let label = if previous_month == Some(first.month()) {
                first.day().to_string()
            } else {
                i18n.date_short(first)
            };
            previous_month = Some(first.month());
            ChartColumn {
                label,
                name: i18n.template(Template::WeekOf {
                    date: &i18n.date_month(first),
                }),
                active: Some(view.played(first, week.last())),
                current: back == 0,
            }
        })
        .collect()
}

/// Les sept jours de la semaine en cours. Un jour à venir ou d'avant la
/// première session n'a pas de barre.
pub fn day_columns(
    view: &SheetView<'_>,
    today: Date,
    first_weekday: Weekday,
    i18n: &I18n,
) -> Vec<ChartColumn> {
    let start = view.detail.days.first().map(|d| d.date);
    Week::containing(today, first_weekday)
        .days()
        .into_iter()
        .map(|date| {
            let measured = date <= today && start.is_some_and(|start| start <= date);
            ChartColumn::day(
                date,
                measured.then(|| view.played(date, date)),
                date == today,
                i18n,
            )
        })
        .collect()
}

/// Le jour d'une session, en tête de sa ligne : « Aujourd'hui », « Hier »,
/// « Ven. 4 déc. », « Mar. 24 oct. 2025 ».
pub fn session_day(day: Date, today: Date, i18n: &I18n) -> String {
    let text = match (today - day).get_days() {
        0 | 1 => i18n.day_from(day, today),
        _ => {
            let date = if day.year() == today.year() {
                i18n.date_short(day)
            } else {
                i18n.template(Template::DateWithYear {
                    date: &i18n.date_short(day),
                    year: &day.year().to_string(),
                })
            };
            i18n.template(Template::SessionDay {
                weekday: &i18n.weekday_short(day),
                date: &date,
            })
        }
    };
    capitalized(&text)
}

/// Le jour d'une session pour un lecteur d'écran : « aujourd'hui »,
/// « hier », sinon la date entière, « vendredi 4 décembre », et l'année
/// quand ce n'est pas celle-ci.
pub fn session_day_spoken(day: Date, today: Date, i18n: &I18n) -> String {
    match (today - day).get_days() {
        0 | 1 => i18n.day_from(day, today),
        _ if day.year() == today.year() => i18n.date_long(day),
        _ => i18n.template(Template::DateWithYear {
            date: &i18n.date_long(day),
            year: &day.year().to_string(),
        }),
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
