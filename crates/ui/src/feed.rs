//! État en direct de l'agent (contracts/ipc.md), en entité GPUI.
//!
//! Un fil lit le socket et poste des [`FeedEvent`] dans un canal ; l'entité
//! les attend, les applique et se redessine. Entre deux messages `live`, le
//! temps de la session passe sans requête : [`Feed::now`] y ajoute ce qui
//! s'est écoulé depuis la réception. Les durées s'affichent à la minute : un
//! minuteur redessine quand le temps de la session ou celui du jour passe à
//! la minute suivante, pas plus souvent (docs/perf/interface-ouverte.md).
//! Hors session, ce minuteur ne tourne pas : le passage de la minute et de
//! minuit ne dépend pas du flux (c'est le minuteur de l'accueil, qui tourne
//! quel que soit l'état du flux).

use std::time::{Duration, Instant};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use jiff::civil::Date;
use tdj_core::model::Precision;
use tdj_core::platform::AutostartState;
use tdj_core::protocol::{AgentMessage, CurrentSession, Live};

use crate::clock::Clock;

/// Pourquoi le suivi n'est plus lu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    /// Le socket est fermé ou n'a jamais ouvert : plus personne ne mesure.
    AgentGone,
    /// L'agent parle une autre version du protocole : il continue de suivre,
    /// mais l'interface ne peut pas le lire (contracts/ipc.md).
    ProtocolMismatch,
}

/// Ce que le fil de lecture apporte.
#[derive(Debug)]
pub enum FeedEvent {
    Live(Live),
    /// Une écriture a touché les stats : les écrans relisent leurs agrégats.
    DataChanged,
    /// La liaison est perdue. Après `AgentGone`, le fil retente de se
    /// connecter : si l'agent revient, `DataChanged` puis `Live` suivent.
    /// `ProtocolMismatch` est le dernier événement du fil.
    Closed(Loss),
}

impl FeedEvent {
    /// `hello` et `result` n'intéressent pas l'état en direct.
    pub fn of(message: AgentMessage) -> Option<FeedEvent> {
        match message {
            AgentMessage::Live(live) => Some(FeedEvent::Live(live)),
            AgentMessage::DataChanged => Some(FeedEvent::DataChanged),
            AgentMessage::Hello(_) | AgentMessage::Result(_) => None,
        }
    }
}

/// Le `live` reçu en dernier, et quand.
#[derive(Debug, Clone)]
pub struct Received {
    live: Live,
    at: Instant,
    /// La session n'a pas avancé depuis le `live` d'avant : le joueur est
    /// absent, et le temps ne s'interpole pas.
    stalled: bool,
}

#[derive(Debug, Clone)]
pub enum FeedState {
    /// Pas encore de nouvelle de l'agent.
    Waiting,
    Lost {
        loss: Loss,
        /// Le dernier nombre connu de programmes non reconnus.
        unrecognized: u32,
    },
    Live(Received),
}

/// L'état en direct à un instant : ce que le bandeau, le total du jour et les
/// signaux affichent, temps écoulé depuis le dernier message compris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedNow {
    Waiting,
    Lost { loss: Loss, unrecognized: u32 },
    Live(LiveNow),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveNow {
    pub current: Option<CurrentSession>,
    /// Temps actif du jour, session en cours comprise.
    pub today_active_ms: i64,
    /// Le jour local où l'agent a écrit ce message : un message d'hier n'est
    /// pas le total d'aujourd'hui.
    pub on: Option<Date>,
    /// Le jour local où la session en cours a commencé : elle compte pour ce
    /// jour-là, entière (FR-054).
    pub session_started_on: Option<Date>,
    pub unrecognized_pending: u32,
    pub degraded: bool,
    pub autostart_disabled: bool,
    pub update_available: Option<String>,
}

impl FeedNow {
    /// Le nombre de programmes non reconnus qui attendent, le dernier connu
    /// quand le suivi est perdu.
    pub fn unrecognized(&self) -> u32 {
        match self {
            FeedNow::Waiting => 0,
            FeedNow::Lost { unrecognized, .. } => *unrecognized,
            FeedNow::Live(live) => live.unrecognized_pending,
        }
    }

    pub fn live(&self) -> Option<&LiveNow> {
        match self {
            FeedNow::Live(live) => Some(live),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct FeedHandle(pub Entity<Feed>);

impl Global for FeedHandle {}

pub struct Feed {
    state: FeedState,
    /// Change à chaque `data_changed`, et quand le suivi est perdu (la
    /// dernière mesure est peut-être écrite) : ce que les écrans ont lu est
    /// périmé.
    data_version: u64,
    /// Le minuteur jusqu'au prochain changement d'une durée affichée, tant
    /// qu'une session avance.
    ticker: Option<Task<()>>,
}

const MINUTE_MS: i64 = 60_000;
/// Au-delà, un agent qui ne répond plus n'a pas de session qui avance : le
/// temps interpolé s'arrête là (l'agent écrit toutes les 10 secondes).
const MAX_INTERPOLATION: Duration = Duration::from_secs(15);

impl Feed {
    fn new() -> Feed {
        Feed {
            state: FeedState::Waiting,
            data_version: 0,
            ticker: None,
        }
    }

    /// Crée l'entité et lance sa boucle, qui attend `events` jusqu'à ce que
    /// l'émetteur disparaisse.
    pub fn start(events: Receiver<FeedEvent>, cx: &mut App) -> Entity<Feed> {
        cx.new(|cx: &mut Context<Feed>| {
            cx.spawn(async move |feed, cx| {
                while let Ok(event) = events.recv().await {
                    if feed
                        .update(cx, |feed, cx| {
                            let at = cx.background_executor().now();
                            feed.apply(event, at, cx)
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            Feed::new()
        })
    }

    fn apply(&mut self, event: FeedEvent, at: Instant, cx: &mut Context<Feed>) {
        self.receive(event, at);
        self.plan_tick(at, cx);
        cx.notify();
    }

    /// Remplace le minuteur : il redessine au prochain changement d'une durée
    /// affichée, puis se replanifie.
    fn plan_tick(&mut self, at: Instant, cx: &mut Context<Feed>) {
        self.ticker = self.next_change(at).map(|wait| {
            cx.spawn(async move |feed, cx| {
                cx.background_executor().timer(wait).await;
                feed.update(cx, |feed, cx| {
                    let at = cx.background_executor().now();
                    feed.plan_tick(at, cx);
                    cx.notify();
                })
                .ok();
            })
        });
    }

    /// Dans combien de temps le temps de la session ou celui du jour change à
    /// l'écran, qui les montre à la minute ; `None` si rien n'avance d'ici le
    /// prochain message. Le total du jour compte même pour une session
    /// commencée la veille : un redessin de trop, au pire.
    fn next_change(&self, at: Instant) -> Option<Duration> {
        let FeedState::Live(received) = &self.state else {
            return None;
        };
        let current = received
            .live
            .current
            .as_ref()
            .filter(|_| !received.stalled)?;
        let waited = at.saturating_duration_since(received.at);
        let left = MAX_INTERPOLATION.checked_sub(waited)?;
        let elapsed = i64::try_from(waited.as_millis()).unwrap_or(i64::MAX);
        let to_next_minute = |ms: i64| match ms.saturating_add(elapsed).max(0) {
            // « 0 min » devient « moins de 1 min » à la première milliseconde.
            0 => 1,
            shown => MINUTE_MS - shown % MINUTE_MS,
        };
        let wait =
            to_next_minute(current.active_ms).min(to_next_minute(received.live.today_active_ms));
        let wait = Duration::from_millis(wait.unsigned_abs());
        (wait <= left).then_some(wait)
    }

    fn receive(&mut self, event: FeedEvent, at: Instant) {
        match event {
            FeedEvent::Live(live) => {
                let stalled = match &self.state {
                    FeedState::Live(before) => same_session_unmoved(&before.live, &live),
                    _ => false,
                };
                self.state = FeedState::Live(Received { live, at, stalled });
            }
            FeedEvent::DataChanged => self.data_version += 1,
            FeedEvent::Closed(loss) => {
                let unrecognized = match &self.state {
                    FeedState::Live(received) => received.live.unrecognized_pending,
                    FeedState::Lost { unrecognized, .. } => *unrecognized,
                    FeedState::Waiting => 0,
                };
                self.state = FeedState::Lost { loss, unrecognized };
                self.data_version += 1;
            }
        }
    }

    #[cfg(test)]
    fn state_for_test(&self) -> FeedState {
        self.state.clone()
    }

    pub fn data_version(&self) -> u64 {
        self.data_version
    }

    /// L'état à `at`, les dates lues dans le fuseau de `clock`.
    pub fn now(&self, at: Instant, clock: &Clock) -> FeedNow {
        match &self.state {
            FeedState::Waiting => FeedNow::Waiting,
            FeedState::Lost { loss, unrecognized } => FeedNow::Lost {
                loss: *loss,
                unrecognized: *unrecognized,
            },
            FeedState::Live(received) => FeedNow::Live(received.now(at, clock)),
        }
    }
}

/// Le même jeu, la même session, et pas une milliseconde de plus de temps
/// actif.
fn same_session_unmoved(before: &Live, after: &Live) -> bool {
    match (&before.current, &after.current) {
        (Some(a), Some(b)) => {
            a.game_id == b.game_id
                && a.session_started_at == b.session_started_at
                && a.active_ms == b.active_ms
        }
        _ => false,
    }
}

impl Received {
    fn now(&self, at: Instant, clock: &Clock) -> LiveNow {
        let live = &self.live;
        let on = clock.date_of(live.now);
        let session_started_on = live
            .current
            .as_ref()
            .and_then(|c| clock.date_of(c.session_started_at));
        // Pendant une session, le temps passe sans message (contracts/ipc.md),
        // mais pas si le joueur est absent ni si l'agent s'est tu.
        let elapsed = if live.current.is_some() && !self.stalled {
            let waited = at.saturating_duration_since(self.at).min(MAX_INTERPOLATION);
            i64::try_from(waited.as_millis()).unwrap_or(0)
        } else {
            0
        };
        // L'agent range la session dans le jour où elle a commencé : ce
        // temps-là n'est dans le total du jour que si ce jour est celui du
        // message.
        let counts_today = session_started_on == on;
        LiveNow {
            current: live.current.clone().map(|c| CurrentSession {
                active_ms: c.active_ms + elapsed,
                ..c
            }),
            today_active_ms: live.today_active_ms + if counts_today { elapsed } else { 0 },
            on,
            session_started_on,
            unrecognized_pending: live.unrecognized_pending,
            degraded: live.precision == Precision::Degraded,
            autostart_disabled: live.autostart == AutostartState::DisabledByUser,
            update_available: live.update_available.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
