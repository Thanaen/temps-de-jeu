//! T015 : avec le vrai exécutable, un second agent s'arrête et le premier
//! répond à l'interface jusqu'à `quit`, après lui avoir donné son état.

use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tdj_core::protocol::{
    AgentMessage, CommandResult, Hello, Outcome, PROTOCOL_VERSION, UiMessage,
};
use tdj_platform::ipc::{Connection, ENDPOINT_ENV, Endpoint};

fn agent_command(data_dir: &Path, endpoint: &Endpoint) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_temps-de-jeu"));
    command
        .arg("--agent")
        .env("TDJ_DATA_DIR", data_dir)
        .env(ENDPOINT_ENV, endpoint.as_os_str())
        // Pas de requête vers GitHub, Steam ni GOG pendant les tests :
        // personne n'écoute ici.
        .env(tdj_net::update::URL_ENV, "http://127.0.0.1:9/")
        .env(tdj_net::metadata::URL_ENV, "http://127.0.0.1:9/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn connect_within(endpoint: &Endpoint, wait: Duration) -> Connection {
    let deadline = Instant::now() + wait;
    loop {
        match Connection::connect(endpoint) {
            Ok(conn) => return conn,
            Err(e) if Instant::now() >= deadline => panic!("agent injoignable : {e}"),
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn wait_with_timeout(mut child: Child, timeout: Duration) -> Output {
    let deadline = Instant::now() + timeout;
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().ok();
            panic!("l'agent ne s'est pas arrêté en {timeout:?}");
        }
        thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn second_agent_steps_aside_and_first_quits_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = if cfg!(windows) {
        Endpoint::new(format!(r"\\.\pipe\tdj-app-test-{}", std::process::id()))
    } else {
        Endpoint::new(dir.path().join("agent.sock"))
    };

    let first = agent_command(dir.path(), &endpoint).spawn().unwrap();
    let mut conn = connect_within(&endpoint, Duration::from_secs(10));
    let agent = conn.hello::<AgentMessage>(&Hello::current("test")).unwrap();
    assert_eq!(agent.protocol, PROTOCOL_VERSION);

    let second = agent_command(dir.path(), &endpoint).spawn().unwrap();
    let second = wait_with_timeout(second, Duration::from_secs(10));
    assert!(second.status.success());
    let stderr = String::from_utf8_lossy(&second.stderr);
    assert!(stderr.contains("un agent tourne déjà"), "{stderr}");

    // L'agent donne son état en direct à qui se connecte (T037), avant de
    // répondre à la commande.
    conn.send(&UiMessage::Quit { request_id: 1 }).unwrap();
    let mut live = 0;
    let reply = loop {
        match conn.recv::<AgentMessage>().unwrap() {
            Some(AgentMessage::Live(_)) => live += 1,
            other => break other,
        }
    };
    assert!(live >= 1, "aucun état en direct reçu");
    assert_eq!(
        reply,
        Some(AgentMessage::Result(CommandResult {
            request_id: 1,
            outcome: Outcome::Done { undo: None }
        }))
    );
    let first = wait_with_timeout(first, Duration::from_secs(10));
    assert!(first.status.success());
}
