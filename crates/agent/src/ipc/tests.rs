use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use tdj_core::model::{GameId, Precision};
use tdj_core::platform::AutostartState;
use tdj_core::protocol::{CommandResult, CurrentSession, ErrorCode, Outcome};
use tdj_platform::ipc::Endpoint;

use crate::inbox::{self, Inbox};

use super::*;

/// Un nom de tube par test : les tests tournent en parallèle dans le même
/// processus, et un tube déjà pris répond `AlreadyRunning`.
fn endpoint(dir: &Path) -> Endpoint {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    if cfg!(windows) {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        Endpoint::new(format!(
            r"\\.\pipe\tdj-agent-test-{}-{n}",
            std::process::id()
        ))
    } else {
        Endpoint::new(dir.join("agent.sock"))
    }
}

fn live(today_active_ms: i64, current: Option<i64>) -> Live {
    Live {
        now: 1_000,
        current: current.map(|active_ms| CurrentSession {
            game_id: GameId(1),
            name: "Hades".into(),
            session_started_at: 0,
            active_ms,
        }),
        today_active_ms,
        unrecognized_pending: 0,
        precision: Precision::Full,
        autostart: AutostartState::Enabled,
        update_available: None,
        update_ready: false,
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    endpoint: Endpoint,
    service: Service,
    inbox: Inbox,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(dir.path());
        let server = Arc::new(Server::bind(&endpoint).unwrap());
        let (doorbell, inbox) = inbox::channel(|| {});
        let service = Service::start(server, "test", doorbell);
        Fixture {
            _dir: dir,
            endpoint,
            service,
            inbox,
        }
    }

    fn next_command(&self) -> Command {
        match self.inbox.wait(Duration::from_secs(5)) {
            Some(Input::Command(command)) => command,
            other => panic!("commande attendue : {other:?}"),
        }
    }

    fn connect(&self) -> Connection {
        let mut conn = Connection::connect(&self.endpoint).unwrap();
        let hello = conn.hello::<AgentMessage>(&Hello::current("ui")).unwrap();
        assert_eq!(hello.protocol, PROTOCOL_VERSION);
        conn
    }
}

fn next(conn: &mut Connection) -> AgentMessage {
    conn.recv::<AgentMessage>().unwrap().unwrap()
}

/// Attend que l'agent ait enregistré la connexion : sa première commande
/// la révèle.
fn registered(fx: &Fixture, conn: &mut Connection) -> ConnectionId {
    conn.send(&UiMessage::Quit { request_id: 0 }).unwrap();
    let command = fx.next_command();
    assert!(command.is_quit());
    command.from
}

#[test]
fn live_goes_out_on_change_not_on_the_passing_of_time() {
    let mut fx = Fixture::new();
    let mut ui = fx.connect();
    let id = registered(&fx, &mut ui);
    let start = Instant::now();

    fx.service.publish(live(0, None), false, start);
    // Même état cinq secondes plus tard : rien. Le temps ne change pas l'état.
    let mut later = live(0, None);
    later.now += 5_000;
    fx.service
        .publish(later, false, start + Duration::from_secs(5));
    // Une session s'ouvre : changement. Ses minutes qui avancent, non.
    fx.service
        .publish(live(0, Some(0)), false, start + Duration::from_secs(6));
    fx.service.publish(
        live(5_000, Some(5_000)),
        false,
        start + Duration::from_secs(11),
    );
    // Dix secondes après le dernier envoi, pendant une session : renvoyé.
    fx.service.publish(
        live(9_000, Some(9_000)),
        true,
        start + Duration::from_secs(16),
    );
    fx.service.reply(
        id,
        AgentMessage::Result(CommandResult {
            request_id: 9,
            outcome: Outcome::Done { undo: None },
        }),
    );

    assert_eq!(next(&mut ui), AgentMessage::Live(live(0, None)));
    assert_eq!(next(&mut ui), AgentMessage::Live(live(0, Some(0))));
    assert_eq!(next(&mut ui), AgentMessage::Live(live(9_000, Some(9_000))));
    assert_eq!(next(&mut ui), AgentMessage::DataChanged);
    assert!(matches!(next(&mut ui), AgentMessage::Result(r) if r.request_id == 9));
}

#[test]
fn a_new_connection_gets_the_latest_live_at_once() {
    let mut fx = Fixture::new();
    fx.service.publish(live(42, None), false, Instant::now());
    let mut ui = fx.connect();
    assert_eq!(next(&mut ui), AgentMessage::Live(live(42, None)));
}

#[test]
fn a_gone_interface_does_not_stop_the_others() {
    let mut fx = Fixture::new();
    let mut gone = fx.connect();
    registered(&fx, &mut gone);
    let mut ui = fx.connect();
    registered(&fx, &mut ui);
    drop(gone);

    let now = Instant::now();
    for i in 0..5 {
        fx.service.publish(live(i, None), true, now);
    }
    // Les cinq états, chacun suivi de son `data_changed`.
    for i in 0..5 {
        assert_eq!(next(&mut ui), AgentMessage::Live(live(i, None)));
        assert_eq!(next(&mut ui), AgentMessage::DataChanged);
    }
}

#[test]
fn commands_are_answered_on_their_own_connection() {
    let fx = Fixture::new();
    let mut ui = fx.connect();
    ui.send(&UiMessage::WipeAll {
        request_id: 4,
        confirmed: tdj_core::protocol::Confirmed,
    })
    .unwrap();
    let command = fx.next_command();
    assert!(!command.is_quit());
    let reply = AgentMessage::Result(CommandResult {
        request_id: 4,
        outcome: Outcome::Failed(ErrorCode::Internal),
    });
    fx.service.reply(command.from, reply.clone());
    assert_eq!(next(&mut ui), reply);
}

#[test]
fn close_lets_the_last_reply_out() {
    let fx = Fixture::new();
    let mut ui = fx.connect();
    ui.send(&UiMessage::Quit { request_id: 7 }).unwrap();
    let command = fx.next_command();
    let done = CommandResult {
        request_id: 7,
        outcome: Outcome::Done { undo: None },
    };
    fx.service.reply(command.from, AgentMessage::Result(done));
    fx.service.close();
    assert!(matches!(next(&mut ui), AgentMessage::Result(r) if r.request_id == 7));
}

/// Une interface figée ne perd rien : ses messages attendent qu'elle relise,
/// et elle reste inscrite.
#[test]
fn a_stalled_interface_catches_up_when_it_reads_again() {
    let mut fx = Fixture::new();
    let mut ui = fx.connect();
    registered(&fx, &mut ui);
    let now = Instant::now();
    for i in 0..300 {
        fx.service.publish(live(i, None), true, now);
    }
    for i in 0..300 {
        assert_eq!(next(&mut ui), AgentMessage::Live(live(i, None)));
        assert_eq!(next(&mut ui), AgentMessage::DataChanged);
    }
}

/// Une interface d'une autre version peut encore arrêter l'agent.
#[test]
fn quit_crosses_protocol_versions() {
    let fx = Fixture::new();
    let mut ui = Connection::connect(&fx.endpoint).unwrap();
    let other = Hello {
        protocol: PROTOCOL_VERSION + 1,
        app_version: "ui".to_owned(),
    };
    ui.hello::<AgentMessage>(&other).unwrap();
    ui.send(&UiMessage::Quit { request_id: 3 }).unwrap();
    assert!(fx.next_command().is_quit());
}
