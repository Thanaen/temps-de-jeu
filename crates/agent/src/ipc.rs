//! Côté agent du socket local (T015, contracts/ipc.md).

use std::sync::mpsc;
use std::thread;

use tdj_core::protocol::{
    AgentMessage, CommandResult, ErrorCode, Hello, Outcome, PROTOCOL_VERSION, UiMessage,
};
use tdj_platform::ipc::{Connection, Server};

/// Sert les connexions jusqu'à ce qu'une interface demande `quit`.
pub fn serve(server: &Server, app_version: &'static str) {
    let (quit_tx, quit_rx) = mpsc::channel::<()>();
    thread::scope(|scope| {
        scope.spawn(move || {
            loop {
                match server.accept() {
                    Ok(conn) => {
                        let quit_tx = quit_tx.clone();
                        thread::spawn(move || handle(conn, app_version, &quit_tx));
                    }
                    Err(e) => eprintln!("temps-de-jeu : connexion refusée : {e}"),
                }
            }
        });
        // `accept` bloque : à la demande d'arrêt, on quitte le processus
        // sans attendre la boucle.
        if quit_rx.recv().is_ok() {
            server.release();
            std::process::exit(0);
        }
    });
}

fn handle(mut conn: Connection, app_version: &str, quit: &mpsc::Sender<()>) {
    let theirs = match conn.hello::<UiMessage>(&Hello::current(app_version)) {
        Ok(hello) => hello,
        Err(e) => {
            eprintln!("temps-de-jeu : échange initial raté : {e}");
            return;
        }
    };
    if theirs.protocol != PROTOCOL_VERSION {
        // L'interface affichera qu'il faut redémarrer l'app ; l'agent continue
        // de suivre et ne comprend pas ses commandes.
        eprintln!(
            "temps-de-jeu : interface {} au protocole {}, agent au protocole {PROTOCOL_VERSION}",
            theirs.app_version, theirs.protocol
        );
        return;
    }
    loop {
        let message = match conn.recv::<UiMessage>() {
            Ok(Some(message)) => message,
            Ok(None) => return,
            Err(e) => {
                eprintln!("temps-de-jeu : message illisible : {e}");
                return;
            }
        };
        let (request_id, outcome) = respond(&message);
        if let Some(request_id) = request_id {
            let reply = AgentMessage::Result(CommandResult {
                request_id,
                outcome,
            });
            if conn.send(&reply).is_err() {
                return;
            }
        }
        if matches!(message, UiMessage::Quit { .. }) {
            let _ = quit.send(());
            return;
        }
    }
}

/// Réponse à une commande. Seul `quit` est servi pour l'instant ; les
/// corrections arrivent avec les lots qui les écrivent en base.
fn respond(message: &UiMessage) -> (Option<u64>, Outcome) {
    let not_yet = Outcome::Failed(ErrorCode::Internal);
    match *message {
        UiMessage::Hello(_) => (None, Outcome::Failed(ErrorCode::Invalid)),
        UiMessage::Quit { request_id } => (Some(request_id), Outcome::Done { undo: None }),
        UiMessage::MarkNotGame { request_id, .. }
        | UiMessage::MarkGame { request_id, .. }
        | UiMessage::RenameGame { request_id, .. }
        | UiMessage::MergeGames { request_id, .. }
        | UiMessage::SplitGame { request_id, .. }
        | UiMessage::DeleteSession { request_id, .. }
        | UiMessage::DeleteGame { request_id, .. }
        | UiMessage::Undo { request_id, .. }
        | UiMessage::RestoreDismissed { request_id, .. }
        | UiMessage::WipeAll { request_id, .. }
        | UiMessage::SetSetting { request_id, .. }
        | UiMessage::RefreshMetadata { request_id, .. } => (Some(request_id), not_yet),
    }
}
