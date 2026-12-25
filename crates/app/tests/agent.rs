//! Avec le vrai exécutable : un second agent s'arrête et le premier répond à
//! l'interface jusqu'à `quit`, après lui avoir donné son état (T015) ; accès
//! à Internet coupé, aucune requête ne part (T057, FR-036).

use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use tdj_core::identity::Title;
use tdj_core::model::{Launcher, SourceKind};
use tdj_core::protocol::{
    AgentMessage, CommandResult, ErrorCode, Hello, Outcome, PROTOCOL_VERSION, Setting, UiMessage,
};
use tdj_platform::ipc::{Connection, ENDPOINT_ENV, Endpoint};
use tdj_store::Store;

/// Pas de requête vers le relais pendant les tests : personne n'écoute ici.
const NOBODY: &str = "http://127.0.0.1:9/";

fn agent_command(data_dir: &Path, endpoint: &Endpoint) -> Command {
    agent_reaching(data_dir, endpoint, NOBODY)
}

/// L'agent, ses requêtes vers le relais envoyées à `web`.
fn agent_reaching(data_dir: &Path, endpoint: &Endpoint, web: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_temps-de-jeu"));
    command
        .arg("--agent")
        .env("TDJ_DATA_DIR", data_dir)
        .env(ENDPOINT_ENV, endpoint.as_os_str())
        .env(tdj_net::RELAY_ENV, web)
        // Derrière un proxy, les requêtes iraient à lui et non à `web`.
        .env_remove("HTTP_PROXY")
        .env_remove("http_proxy")
        .env_remove("HTTPS_PROXY")
        .env_remove("https_proxy")
        .env_remove("ALL_PROXY")
        .env_remove("all_proxy")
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

fn endpoint_in(dir: &Path, name: &str) -> Endpoint {
    if cfg!(windows) {
        Endpoint::new(format!(r"\\.\pipe\tdj-{name}-{}", std::process::id()))
    } else {
        Endpoint::new(dir.join(format!("{name}.sock")))
    }
}

/// Le message suivant qui n'est pas l'état en direct.
fn reply(conn: &mut Connection) -> Option<AgentMessage> {
    loop {
        match conn.recv::<AgentMessage>().unwrap() {
            Some(AgentMessage::Live(_) | AgentMessage::DataChanged) => {}
            other => return other,
        }
    }
}

fn result(request_id: u64, outcome: Outcome) -> Option<AgentMessage> {
    Some(AgentMessage::Result(CommandResult {
        request_id,
        outcome,
    }))
}

#[test]
fn second_agent_steps_aside_and_first_quits_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = endpoint_in(dir.path(), "app-test");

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
            // Un programme ouvert sur la machine de test s'écrit en base.
            Some(AgentMessage::DataChanged) => {}
            other => break other,
        }
    };
    assert!(live >= 1, "aucun état en direct reçu");
    assert_eq!(reply, result(1, Outcome::Done { undo: None }));
    let first = wait_with_timeout(first, Duration::from_secs(10));
    assert!(first.status.success());
}

/// Un serveur local qui compte les connexions reçues sans jamais répondre.
fn counting_server() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    thread::spawn(move || {
        // Chaque connexion est gardée ouverte : la requête attend sa réponse
        // sans jamais la recevoir, et ne se refait pas.
        let mut kept = Vec::new();
        for stream in listener.incoming().flatten() {
            counted.fetch_add(1, Ordering::SeqCst);
            kept.push(stream);
        }
    });
    (url, count)
}

/// FR-036 : accès coupé, ni jaquette, ni nom officiel, ni vérification de
/// mise à jour ne partent ; la bascule de l'interface le rend, et les
/// requêtes repartent.
#[test]
fn nothing_leaves_while_internet_access_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = endpoint_in(dir.path(), "app-internet");
    {
        let mut store = Store::open(&dir.path().join(tdj_store::DATABASE_FILE)).unwrap();
        let hades = Title {
            name: "Hades".into(),
            source: SourceKind::Launcher(Launcher::Steam),
            external_id: "1145360".into(),
        };
        store.game_for_title(&hades, 0).unwrap();
        store.set_internet_access(false).unwrap();
    }
    let (web, asked) = counting_server();

    let agent = agent_reaching(dir.path(), &endpoint, &web).spawn().unwrap();
    let mut conn = connect_within(&endpoint, Duration::from_secs(10));
    conn.hello::<AgentMessage>(&Hello::current("test")).unwrap();
    // Le premier état en direct suit le premier sondage, qui aurait lancé
    // les requêtes.
    assert!(matches!(
        conn.recv::<AgentMessage>().unwrap(),
        Some(AgentMessage::Live(_))
    ));
    thread::sleep(Duration::from_secs(2));
    assert_eq!(asked.load(Ordering::SeqCst), 0, "une requête est partie");

    conn.send(&Setting::InternetAccess(true).message(2))
        .unwrap();
    assert_eq!(reply(&mut conn), result(2, Outcome::Done { undo: None }));
    // Sans attendre le sondage suivant, dix secondes plus tard hors
    // session ; la marge couvre une machine de CI chargée.
    let deadline = Instant::now() + Duration::from_secs(6);
    while asked.load(Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < deadline,
            "aucune requête après le retour de l'accès"
        );
        thread::sleep(Duration::from_millis(100));
    }

    // Une copie que Velopack n'a pas installée n'a rien à installer.
    conn.send(&UiMessage::InstallUpdate { request_id: 4 })
        .unwrap();
    assert_eq!(
        reply(&mut conn),
        result(4, Outcome::Failed(ErrorCode::Invalid))
    );

    conn.send(&UiMessage::Quit { request_id: 3 }).unwrap();
    assert_eq!(reply(&mut conn), result(3, Outcome::Done { undo: None }));
    let agent = wait_with_timeout(agent, Duration::from_secs(10));
    assert!(agent.status.success());
}
