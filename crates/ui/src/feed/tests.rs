use gpui::TestAppContext;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tdj_core::model::{GameId, Precision};
use tdj_core::platform::AutostartState;

use super::*;

/// Le samedi 5 décembre 2026 à 21 h 36 UTC.
const NOW: i64 = 1_796_506_560_000;
const MINUTE: i64 = 60_000;

fn clock() -> Clock {
    Clock::fixed(Timestamp::from_millisecond(NOW).unwrap(), TimeZone::UTC)
}

fn live(current: bool) -> Live {
    Live {
        now: NOW,
        current: current.then(|| CurrentSession {
            game_id: GameId(1),
            name: "Astérie".into(),
            // Commencée à 20 h 12, le même jour.
            session_started_at: NOW - 84 * MINUTE,
            active_ms: MINUTE,
        }),
        today_active_ms: 10 * MINUTE,
        unrecognized_pending: 2,
        precision: Precision::Degraded,
        autostart: AutostartState::DisabledByUser,
        update_available: Some("0.2.0".into()),
    }
}

fn after(live: &Live, active_ms: i64) -> Live {
    let mut next = live.clone();
    next.current.as_mut().unwrap().active_ms = active_ms;
    next
}

fn live_now(feed: &Feed, at: Instant) -> LiveNow {
    match feed.now(at, &clock()) {
        FeedNow::Live(live) => live,
        other => panic!("{other:?}"),
    }
}

#[test]
fn nothing_is_known_before_the_first_message() {
    assert_eq!(Feed::new().now(Instant::now(), &clock()), FeedNow::Waiting);
}

#[test]
fn a_session_moves_on_between_two_messages() {
    let mut feed = Feed::new();
    let t0 = Instant::now();
    feed.receive(FeedEvent::Live(live(true)), t0);
    let now = live_now(&feed, t0 + Duration::from_millis(7_400));
    assert_eq!(now.current.unwrap().active_ms, MINUTE + 7_400);
    assert_eq!(now.today_active_ms, 10 * MINUTE + 7_400);
    assert!(now.degraded && now.autostart_disabled);
    assert_eq!(now.unrecognized_pending, 2);
    assert_eq!(now.update_available.as_deref(), Some("0.2.0"));
}

#[test]
fn time_stands_still_without_a_session() {
    let mut feed = Feed::new();
    let t0 = Instant::now();
    feed.receive(FeedEvent::Live(live(false)), t0);
    let now = live_now(&feed, t0 + Duration::from_secs(60));
    assert_eq!(now.current, None);
    assert_eq!(now.today_active_ms, 10 * MINUTE);
}

#[test]
fn a_session_of_another_day_does_not_move_today() {
    // Après minuit, la session commencée hier ne fait pas avancer
    // aujourd'hui : l'agent la range le jour où elle a commencé (FR-054).
    let mut feed = Feed::new();
    let t0 = Instant::now();
    let mut yesterday = live(true);
    yesterday.current.as_mut().unwrap().session_started_at = NOW - 25 * 60 * MINUTE;
    feed.receive(FeedEvent::Live(yesterday), t0);
    let now = live_now(&feed, t0 + Duration::from_secs(4));
    assert_eq!(now.today_active_ms, 10 * MINUTE);
    assert_eq!(now.current.unwrap().active_ms, MINUTE + 4_000);
}

#[test]
fn a_silent_agent_stops_the_interpolation_after_15_seconds() {
    let mut feed = Feed::new();
    let t0 = Instant::now();
    feed.receive(FeedEvent::Live(live(true)), t0);
    let now = live_now(&feed, t0 + Duration::from_secs(300));
    assert_eq!(now.current.unwrap().active_ms, MINUTE + 15_000);
    assert_eq!(now.today_active_ms, 10 * MINUTE + 15_000);
}

#[test]
fn an_absent_player_stops_the_time_when_two_messages_show_no_progress() {
    let mut feed = Feed::new();
    let t0 = Instant::now();
    let first = live(true);
    feed.receive(FeedEvent::Live(first.clone()), t0);
    // Dix secondes plus tard, la session n'a pas bougé d'une milliseconde.
    let t1 = t0 + Duration::from_secs(10);
    feed.receive(FeedEvent::Live(first.clone()), t1);
    let now = live_now(&feed, t1 + Duration::from_secs(5));
    assert_eq!(now.current.unwrap().active_ms, MINUTE);
    // Le joueur revient : le temps repart.
    let t2 = t1 + Duration::from_secs(10);
    feed.receive(FeedEvent::Live(after(&first, MINUTE + 3_000)), t2);
    let now = live_now(&feed, t2 + Duration::from_secs(2));
    assert_eq!(now.current.unwrap().active_ms, MINUTE + 5_000);
}

#[test]
fn closing_is_one_event_that_keeps_the_last_known_programs_and_rereads_the_base() {
    let mut feed = Feed::new();
    let t0 = Instant::now();
    feed.receive(FeedEvent::Live(live(true)), t0);
    let before = feed.data_version();
    feed.receive(FeedEvent::Closed(Loss::AgentGone), t0);
    assert_eq!(
        feed.now(t0, &clock()),
        FeedNow::Lost {
            loss: Loss::AgentGone,
            unrecognized: 2
        }
    );
    assert_eq!(feed.now(t0, &clock()).unrecognized(), 2);
    // La dernière mesure est peut-être écrite : les écrans relisent.
    assert!(feed.data_version() > before);
}

#[test]
fn data_changed_bumps_the_version() {
    let mut feed = Feed::new();
    feed.receive(FeedEvent::DataChanged, Instant::now());
    assert_eq!(feed.data_version(), 1);
}

#[test]
fn dates_are_read_in_the_zone_of_the_interface() {
    let mut feed = Feed::new();
    feed.receive(FeedEvent::Live(live(true)), Instant::now());
    let paris = Clock::fixed(
        Timestamp::from_millisecond(NOW).unwrap(),
        TimeZone::get("Europe/Paris").unwrap(),
    );
    let FeedNow::Live(now) = feed.now(Instant::now(), &paris) else {
        panic!()
    };
    // À Paris (UTC+1), il est 22 h 36 : toujours samedi.
    assert_eq!(now.on.unwrap().to_string(), "2026-12-05");
    assert_eq!(now.session_started_on.unwrap().to_string(), "2026-12-05");
    let tokyo = Clock::fixed(
        Timestamp::from_millisecond(NOW).unwrap(),
        TimeZone::get("Asia/Tokyo").unwrap(),
    );
    let FeedNow::Live(now) = feed.now(Instant::now(), &tokyo) else {
        panic!()
    };
    assert_eq!(now.on.unwrap().to_string(), "2026-12-06");
}

#[gpui::test]
async fn the_entity_waits_for_the_channel_and_ticks_only_during_a_session(cx: &mut TestAppContext) {
    let (events, inbox) = async_channel::unbounded();
    let feed = cx.update(|cx| Feed::start(inbox, cx));
    let send = |event| events.try_send(event).unwrap();
    let ticking = |cx: &mut TestAppContext| feed.read_with(cx, |feed, _| feed.ticker.is_some());

    assert!(!ticking(cx));
    send(FeedEvent::Live(live(false)));
    cx.run_until_parked();
    assert!(!ticking(cx), "rien ne tourne hors session");
    send(FeedEvent::Live(live(true)));
    cx.run_until_parked();
    assert!(ticking(cx));
    send(FeedEvent::DataChanged);
    send(FeedEvent::Live(live(false)));
    cx.run_until_parked();
    assert!(!ticking(cx), "le minuteur s'arrête avec la session");
    assert_eq!(feed.read_with(cx, |feed, _| feed.data_version()), 1);
    send(FeedEvent::Closed(Loss::ProtocolMismatch));
    cx.run_until_parked();
    let state = feed.read_with(cx, |feed, _| feed.state_for_test());
    assert!(matches!(
        state,
        FeedState::Lost {
            loss: Loss::ProtocolMismatch,
            ..
        }
    ));
}
