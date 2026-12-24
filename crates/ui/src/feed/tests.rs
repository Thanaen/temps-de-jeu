use std::cell::Cell;
use std::rc::Rc;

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
        update_ready: true,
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
    assert!(now.update_ready);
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
    // À une seconde de « 1 min » : le minuteur a une minute à attendre.
    send(FeedEvent::Live(after(&live(true), MINUTE - 1_000)));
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

fn next_change(message: Live, stalled: bool, after: Duration) -> Option<Duration> {
    let t0 = Instant::now();
    let received = Received {
        live: message,
        at: t0,
        stalled,
    };
    received.next_change(t0 + after)
}

#[test]
fn the_next_shown_minute_comes_from_the_session_or_the_day() {
    let at = Duration::from_millis;
    // Session à 1 min, jour à 10 min : rien ne change dans les 15 s.
    assert_eq!(next_change(live(true), false, at(0)), None);
    assert_eq!(
        next_change(after(&live(true), MINUTE - 1_000), false, at(0)),
        Some(at(1_000))
    );
    let mut day = live(true);
    day.today_active_ms = 10 * MINUTE + 50_000;
    assert_eq!(next_change(day.clone(), false, at(0)), Some(at(10_000)));
    assert_eq!(next_change(day.clone(), false, at(4_000)), Some(at(6_000)));
    assert_eq!(
        next_change(day, false, at(10_000)),
        None,
        "déjà passé, la suivante est trop loin"
    );
}

#[test]
fn nothing_is_planned_without_a_moving_session() {
    let soon = after(&live(true), MINUTE - 1_000);
    assert_eq!(next_change(live(false), false, Duration::ZERO), None);
    assert_eq!(
        next_change(soon.clone(), true, Duration::ZERO),
        None,
        "joueur absent"
    );
    assert_eq!(
        next_change(soon, false, MAX_INTERPOLATION),
        None,
        "agent muet"
    );
}

#[test]
fn zero_and_below_change_when_the_time_passes_zero() {
    let mut message = after(&live(true), 0);
    message.today_active_ms = 0;
    assert_eq!(
        next_change(message.clone(), false, Duration::ZERO),
        Some(Duration::from_millis(1))
    );
    message.current.as_mut().unwrap().active_ms = -5_000;
    message.today_active_ms = MINUTE / 2;
    assert_eq!(
        next_change(message, false, Duration::ZERO),
        Some(Duration::from_millis(5_001))
    );
}

/// Compte les redessins que demande l'entité.
fn redraws(feed: &Entity<Feed>, cx: &mut TestAppContext) -> Rc<Cell<u32>> {
    let count = Rc::new(Cell::new(0));
    let counted = count.clone();
    cx.update(|cx| {
        cx.observe(feed, move |_, _| counted.set(counted.get() + 1))
            .detach()
    });
    count
}

#[gpui::test]
async fn a_shown_minute_changes_on_time(cx: &mut TestAppContext) {
    let (events, inbox) = async_channel::unbounded();
    let feed = cx.update(|cx| Feed::start(inbox, cx));
    let count = redraws(&feed, cx);
    // La session passe à « 1 min » dans 1 s, le jour à « 11 min » dans 5 s.
    let mut message = after(&live(true), MINUTE - 1_000);
    message.today_active_ms = 10 * MINUTE + 55_000;
    events.try_send(FeedEvent::Live(message)).unwrap();
    cx.run_until_parked();
    assert_eq!(count.get(), 1);
    cx.executor().advance_clock(Duration::from_millis(999));
    assert_eq!(count.get(), 1, "rien ne change à l'écran avant la minute");
    cx.executor().advance_clock(Duration::from_millis(1));
    assert_eq!(count.get(), 2, "la session passe à 1 min");
    cx.executor().advance_clock(Duration::from_secs(4));
    assert_eq!(count.get(), 3, "le jour passe à 11 min");
    cx.executor().advance_clock(Duration::from_secs(60));
    assert_eq!(count.get(), 3, "sans message, le temps s'arrête après 15 s");
}

/// Garde-fou de docs/perf/interface-ouverte.md : dix minutes de jeu, un
/// message toutes les 10 s comme l'agent (contracts/ipc.md). Chaque message
/// redessine, puis la session et le jour changent de minute une fois par
/// minute chacun, entre deux messages : 60 + 20 redessins, pas 60 + 600.
#[gpui::test]
async fn ten_minutes_of_play_redraw_once_per_shown_minute(cx: &mut TestAppContext) {
    let (events, inbox) = async_channel::unbounded();
    let feed = cx.update(|cx| Feed::start(inbox, cx));
    let count = redraws(&feed, cx);
    let start = after(&live(true), 3_000);
    for step in 0..60 {
        let mut message = after(&start, 3_000 + step * 10_000);
        message.today_active_ms = 47_000 + step * 10_000;
        events.try_send(FeedEvent::Live(message)).unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(10));
    }
    assert_eq!(count.get(), 60 + 20);
}
