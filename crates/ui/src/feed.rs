//! État en direct de l'agent (contracts/ipc.md), en entité GPUI.
//!
//! Un fil lit le socket et poste des [`FeedEvent`] ; l'entité les applique et
//! se redessine. Entre deux messages `live`, le temps de la session passe sans
//! requête : [`Feed::live_now`] y ajoute ce qui s'est écoulé depuis la
//! réception, et l'entité se notifie à la seconde pendant une session pour que
//! le bandeau avance. Hors session, elle ne se notifie qu'à la demi-minute, de
//! quoi voir passer minuit.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use gpui::{App, AppContext as _, Context, Entity, Global};
use tdj_core::protocol::{AgentMessage, CurrentSession, Live};

/// Ce que le fil de lecture apporte.
#[derive(Debug)]
pub enum FeedEvent {
    Live(Live),
    /// Une écriture a touché les stats : l'accueil relit ses agrégats.
    DataChanged,
    /// Le socket est fermé : plus personne ne suit.
    Closed,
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
struct Received {
    live: Live,
    at: Instant,
}

/// L'état en direct à un instant : ce que le bandeau et le total du jour
/// affichent, temps écoulé depuis le dernier message compris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveNow {
    pub current: Option<CurrentSession>,
    /// Temps actif du jour, session en cours comprise.
    pub today_active_ms: i64,
    pub unrecognized_pending: u32,
    pub degraded: bool,
    pub autostart_disabled: bool,
    pub update_available: Option<String>,
}

#[derive(Clone)]
pub struct FeedHandle(pub Entity<Feed>);

impl Global for FeedHandle {}

pub struct Feed {
    received: Option<Received>,
    closed: bool,
    /// Change à chaque `data_changed` : ce que les écrans ont lu est périmé.
    data_version: u64,
    events: Receiver<FeedEvent>,
    last_tick: Instant,
}

const POLL: Duration = Duration::from_millis(250);
const SECOND: Duration = Duration::from_secs(1);
const IDLE_TICK: Duration = Duration::from_secs(30);

impl Feed {
    /// Crée l'entité et lance sa boucle, qui sonde `events` en tâche de fond.
    pub fn start(events: Receiver<FeedEvent>, cx: &mut App) -> Entity<Feed> {
        cx.new(|cx: &mut Context<Feed>| {
            cx.spawn(async move |feed, cx| {
                loop {
                    cx.background_executor().timer(POLL).await;
                    if feed
                        .update(cx, |feed, cx| feed.pump(Instant::now(), cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            Feed {
                received: None,
                closed: false,
                data_version: 0,
                events,
                last_tick: Instant::now(),
            }
        })
    }

    /// Applique ce qui est arrivé ; se notifie s'il y a du neuf ou si une
    /// seconde de session a passé.
    fn pump(&mut self, now: Instant, cx: &mut Context<Feed>) {
        let mut changed = false;
        loop {
            match self.events.try_recv() {
                Ok(event) => {
                    self.apply(event, now);
                    changed = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !self.closed {
                        self.closed = true;
                        changed = true;
                    }
                    break;
                }
            }
        }
        let tick = if self.playing() { SECOND } else { IDLE_TICK };
        if changed || now.duration_since(self.last_tick) >= tick {
            self.last_tick = now;
            cx.notify();
        }
    }

    pub fn apply(&mut self, event: FeedEvent, now: Instant) {
        match event {
            FeedEvent::Live(live) => {
                self.closed = false;
                self.received = Some(Received { live, at: now });
            }
            FeedEvent::DataChanged => self.data_version += 1,
            FeedEvent::Closed => self.closed = true,
        }
    }

    pub fn data_version(&self) -> u64 {
        self.data_version
    }

    /// L'agent a répondu, puis s'est tu : personne ne mesure.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn playing(&self) -> bool {
        !self.closed
            && self
                .received
                .as_ref()
                .is_some_and(|r| r.live.current.is_some())
    }

    /// L'état à `now`, ou `None` avant le premier message et après la
    /// fermeture du socket.
    pub fn live_now(&self, now: Instant) -> Option<LiveNow> {
        let received = self.received.as_ref().filter(|_| !self.closed)?;
        let live = &received.live;
        // Pendant une session, le temps passe sans message (contracts/ipc.md).
        let elapsed = if live.current.is_some() {
            i64::try_from(now.saturating_duration_since(received.at).as_millis()).unwrap_or(0)
        } else {
            0
        };
        Some(LiveNow {
            current: live.current.clone().map(|c| CurrentSession {
                active_ms: c.active_ms + elapsed,
                ..c
            }),
            today_active_ms: live.today_active_ms + elapsed,
            unrecognized_pending: live.unrecognized_pending,
            degraded: live.precision == tdj_core::model::Precision::Degraded,
            autostart_disabled: live.autostart
                == tdj_core::platform::AutostartState::DisabledByUser,
            update_available: live.update_available.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use tdj_core::model::{GameId, Precision};
    use tdj_core::platform::AutostartState;

    use super::*;

    fn live(current: bool) -> Live {
        Live {
            now: 0,
            current: current.then(|| CurrentSession {
                game_id: GameId(1),
                name: "Astérie".into(),
                session_started_at: 0,
                active_ms: 60_000,
            }),
            today_active_ms: 600_000,
            unrecognized_pending: 2,
            precision: Precision::Degraded,
            autostart: AutostartState::DisabledByUser,
            update_available: Some("0.2.0".into()),
        }
    }

    fn feed() -> Feed {
        Feed {
            received: None,
            closed: false,
            data_version: 0,
            events: mpsc::channel().1,
            last_tick: Instant::now(),
        }
    }

    #[test]
    fn nothing_is_known_before_the_first_message() {
        assert_eq!(feed().live_now(Instant::now()), None);
    }

    #[test]
    fn a_session_moves_on_between_two_messages() {
        let mut feed = feed();
        let t0 = Instant::now();
        feed.apply(FeedEvent::Live(live(true)), t0);
        let now = feed.live_now(t0 + Duration::from_millis(7_400)).unwrap();
        assert_eq!(now.current.unwrap().active_ms, 67_400);
        assert_eq!(now.today_active_ms, 607_400);
        assert!(now.degraded && now.autostart_disabled);
        assert_eq!(now.unrecognized_pending, 2);
        assert_eq!(now.update_available.as_deref(), Some("0.2.0"));
    }

    #[test]
    fn time_stands_still_without_a_session() {
        let mut feed = feed();
        let t0 = Instant::now();
        feed.apply(FeedEvent::Live(live(false)), t0);
        let now = feed.live_now(t0 + Duration::from_secs(60)).unwrap();
        assert_eq!(now.current, None);
        assert_eq!(now.today_active_ms, 600_000);
    }

    #[test]
    fn a_closed_socket_leaves_no_state_and_a_new_message_reopens_it() {
        let mut feed = feed();
        let t0 = Instant::now();
        feed.apply(FeedEvent::Live(live(true)), t0);
        feed.apply(FeedEvent::Closed, t0);
        assert!(feed.is_closed());
        assert_eq!(feed.live_now(t0), None);
        feed.apply(FeedEvent::Live(live(true)), t0);
        assert!(feed.live_now(t0).is_some());
    }

    #[test]
    fn data_changed_bumps_the_version() {
        let mut feed = feed();
        feed.apply(FeedEvent::DataChanged, Instant::now());
        assert_eq!(feed.data_version(), 1);
    }
}
