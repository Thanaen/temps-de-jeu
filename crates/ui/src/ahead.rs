//! L'avance du direct sur la base, commune à l'accueil et à l'Historique.
//!
//! Entre deux écritures de l'agent (toutes les minutes), la base retarde sur
//! les sessions ouvertes. Deux avances la rattrapent, sans se recouvrir :
//! le total du jour de l'agent pour aujourd'hui, qui ne compte que les
//! sessions d'aujourd'hui, et la session en cours au jour où elle compte si
//! elle a commencé un autre jour (FR-054). Chaque avance va aussi à sa
//! session et à son jeu quand on les connaît, pour que les totaux se
//! recoupent (DESIGN.md, règle 16).

use std::cmp::Reverse;
use std::ops::RangeInclusive;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use tdj_core::model::GameId;
use tdj_core::protocol::CurrentSession;
use tdj_store::{GameTotal, OpenSession};

use crate::feed::LiveNow;

/// Les avances du direct sur une suite de jours.
pub struct Aheads<'a>(Vec<Ahead<'a>>);

/// Ce que le direct ajoute à un jour depuis le dernier point de contrôle,
/// et la session à qui le compter quand on la connaît.
#[derive(Clone, Copy)]
struct Ahead<'a> {
    day: Date,
    by: Duration,
    credit: Option<Credit<'a>>,
}

/// La session ouverte qui reçoit une avance, et son jeu.
#[derive(Clone, Copy)]
struct Credit<'a> {
    /// Son début, en millisecondes : ce qui la désigne dans le direct.
    session: i64,
    game: GameId,
    name: &'a str,
}

impl<'a> From<&'a CurrentSession> for Credit<'a> {
    fn from(current: &'a CurrentSession) -> Self {
        Credit {
            session: current.session_started_at,
            game: current.game_id,
            name: &current.name,
        }
    }
}

impl<'a> From<&'a OpenSession> for Credit<'a> {
    fn from(open: &'a OpenSession) -> Self {
        Credit {
            session: open.started_at.as_millisecond(),
            game: open.game,
            name: &open.name,
        }
    }
}

impl<'a> Aheads<'a> {
    /// Les avances des jours `days`, et d'eux seuls. `open` : les sessions
    /// ouvertes de la base, quel que soit leur jour ; `stored_today` : le
    /// temps d'aujourd'hui en base.
    ///
    /// Le total du jour de l'agent va à la session en cours si elle a
    /// commencé aujourd'hui, sinon à la seule autre session ouverte du jour.
    /// S'il y en a plusieurs, il ne va à aucune : le jour avance, mais pas
    /// ses jeux, jusqu'au point de contrôle suivant.
    ///
    /// Le jour où la session en cours a commencé est celui de la base, que
    /// l'agent lit aussi pour son total : après un changement de fuseau,
    /// l'horloge de l'interface peut en dater un autre. Elle ne sert que pour
    /// une session que la base lue n'a pas encore.
    pub fn of(
        open: &'a [OpenSession],
        stored_today: Duration,
        live: Option<&'a LiveNow>,
        today: Date,
        days: RangeInclusive<Date>,
    ) -> Aheads<'a> {
        // Hors d'une session, le direct n'a rien à ajouter : la base est
        // juste.
        let Some((live, current)) = live.and_then(|live| Some((live, live.current.as_ref()?)))
        else {
            return Aheads(Vec::new());
        };
        let fresh = live.on == Some(today);
        let stored = open.iter().find(|o| measures(current, o.started_at));
        let started_today = stored.map(|o| o.date).or(live.session_started_on) == Some(today);
        let mut aheads = Vec::new();
        if fresh {
            let by = Duration::from_millis(live.today_active_ms.max(0) as u64)
                .saturating_sub(stored_today);
            let credit = if started_today {
                Some(Credit::from(current))
            } else {
                exactly_one(
                    open.iter()
                        .filter(|o| o.date == today && !measures(current, o.started_at)),
                )
                .map(Credit::from)
            };
            aheads.push(Ahead {
                day: today,
                by,
                credit,
            });
        }
        // Commencée un autre jour (passé minuit), ou message de l'agent d'un
        // autre jour : ce qu'elle a mesuré depuis son dernier point de
        // contrôle.
        if let Some(open) = stored
            && !(fresh && started_today)
        {
            aheads.push(Ahead {
                day: open.date,
                by: Duration::from_millis(current.active_ms.max(0) as u64)
                    .saturating_sub(open.active),
                credit: Some(Credit::from(current)),
            });
        }
        aheads.retain(|a| days.contains(&a.day));
        Aheads(aheads)
    }

    /// Ce qu'elles ajoutent en tout.
    pub fn total(&self) -> Duration {
        self.0.iter().map(|a| a.by).sum()
    }

    /// Celles des jours `days`.
    pub fn only(&self, days: RangeInclusive<Date>) -> Aheads<'a> {
        Aheads(
            self.0
                .iter()
                .copied()
                .filter(|a| days.contains(&a.day))
                .collect(),
        )
    }

    /// Ce qu'elles ajoutent au jour `date`.
    pub fn on(&self, date: Date) -> Duration {
        self.only(date..=date).total()
    }

    /// Ce qu'elles ajoutent à la session qui a commencé à `started_at`.
    pub fn of_session(&self, started_at: Timestamp) -> Duration {
        self.0
            .iter()
            .filter(|a| {
                a.credit
                    .is_some_and(|c| c.session == started_at.as_millisecond())
            })
            .map(|a| a.by)
            .sum()
    }

    /// Les jeux avec le temps des avances en plus, reclassés. Un jeu ouvert
    /// depuis moins d'un point de contrôle n'est pas encore dans la liste.
    pub fn credit(&self, games: &[GameTotal]) -> Vec<GameTotal> {
        let mut games = games.to_vec();
        for (credit, by) in self.credited() {
            match games.iter_mut().find(|g| g.id == credit.game) {
                Some(game) => game.active += by,
                None => games.push(GameTotal {
                    id: credit.game,
                    name: credit.name.to_owned(),
                    active: by,
                }),
            }
        }
        GameTotal::rank(&mut games);
        games
    }

    /// Les morceaux d'une barre, avec le temps des avances en plus, du plus
    /// joué au moins joué, comme la base les range.
    pub fn credit_parts(
        &self,
        parts: impl IntoIterator<Item = (GameId, Duration)>,
    ) -> Vec<(GameId, Duration)> {
        let mut parts: Vec<_> = parts.into_iter().collect();
        for (credit, by) in self.credited() {
            match parts.iter_mut().find(|(id, _)| *id == credit.game) {
                Some((_, active)) => *active += by,
                None => parts.push((credit.game, by)),
            }
        }
        parts.sort_by_key(|&(id, active)| (Reverse(active), id.0));
        parts
    }

    /// Les avances non nulles qui ont une session à qui aller.
    fn credited(&self) -> impl Iterator<Item = (Credit<'a>, Duration)> + '_ {
        self.0
            .iter()
            .filter(|a| !a.by.is_zero())
            .filter_map(|a| Some((a.credit?, a.by)))
    }
}

/// La session que l'agent mesure est celle qui a commencé à `started_at`.
pub fn measures(current: &CurrentSession, started_at: Timestamp) -> bool {
    started_at.as_millisecond() == current.session_started_at
}

/// Le seul élément de `items`, s'il n'y en a qu'un.
fn exactly_one<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}
