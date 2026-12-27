//! Les amis vus dans la partie Steam en cours (specs/002-amis-de-jeu).
//!
//! Une fois par minute, tant qu'un jeu Steam a une session ouverte, l'agent
//! se relance avec [`READ_ARG`] : ce processus fait un relevé, l'écrit en
//! JSON sur sa sortie et finit. L'agent ne charge donc jamais la DLL de
//! Steam, et n'attend pas : le relevé est repris au sondage suivant.
//!
//! Le temps joué entre deux relevés va à la session et aux amis du second :
//! le temps actif, comme partout ailleurs, pour qu'un ami n'ait jamais plus
//! de temps que la session. Un ami qui n'est pas dans la liste n'est nommé
//! nulle part, journal compris.
//!
//! En essai : seulement dans le build perso, sous Windows ([`ENABLED`]).

use std::io::Read as _;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use tdj_core::clock::Timestamp;
use tdj_core::friends::Reading;
use tdj_core::model::SessionId;
use tdj_store::Store;

use crate::report;

/// Argument qui fait de l'exécutable de l'app un relevé des amis.
const READ_ARG: &str = "--steam-friends";

const ENABLED: bool = cfg!(all(windows, feature = "perso"));

/// Entre deux relevés.
const PACE: Duration = Duration::from_secs(60);
/// Au-delà, l'ordinateur dormait ou Steam ne répondait plus : ce temps n'est
/// donné à personne.
const LONGEST_GAP: Duration = Duration::from_secs(150);
/// Un relevé prend quelques dizaines de millisecondes.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Fait un relevé. `None` : Steam ne répond pas, ou aucun jeu Steam ne
/// tourne.
pub type ReadFn = Arc<dyn Fn() -> Option<Reading> + Send + Sync>;

/// La session ouverte d'un jeu Steam.
#[derive(Debug, Clone)]
pub struct Playing {
    /// Les identifiants Steam du jeu : plusieurs s'il en réunit d'autres.
    pub apps: Vec<u32>,
    pub session: SessionId,
    /// Distingue deux sessions au même numéro : la base redonne celui de la
    /// dernière effacée.
    pub started_at: Timestamp,
    /// Temps actif acquis : il ne recule jamais.
    pub active_ms: i64,
}

/// Le dernier relevé reçu.
#[derive(Debug)]
struct Last {
    playing: Playing,
    /// Quand il a été demandé.
    at: Instant,
}

pub struct Friends {
    read: ReadFn,
    /// Le relevé en route, demandé à `asked`.
    pending: Option<Receiver<Option<Reading>>>,
    asked: Option<Instant>,
    last: Option<Last>,
}

impl Friends {
    /// `None` hors de l'essai.
    pub fn of_this_app() -> Option<Friends> {
        if !ENABLED {
            return None;
        }
        let exe = std::env::current_exe()
            .inspect_err(|e| report(format!("amis : exécutable de l'app : {e}")))
            .ok()?;
        Some(Friends::new(Arc::new(move || read_apart(&exe))))
    }

    pub fn new(read: ReadFn) -> Friends {
        Friends {
            read,
            pending: None,
            asked: None,
            last: None,
        }
    }

    /// Aucun relevé n'est en route.
    #[cfg(test)]
    pub(crate) fn is_settled(&self) -> bool {
        self.pending.is_none()
    }

    /// Reprend le relevé arrivé, puis en demande un s'il est temps.
    /// `playing` donne les sessions ouvertes de jeux Steam.
    pub fn poll(
        &mut self,
        store: &mut Store,
        playing: impl Fn(&Store) -> Vec<Playing>,
        now: Instant,
    ) {
        if let (Some(inbox), Some(at)) = (&self.pending, self.asked) {
            match inbox.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(reading) => {
                    self.pending = None;
                    if let Some(reading) = reading
                        && let Some(playing) = playing(store)
                            .into_iter()
                            .find(|playing| playing.apps.contains(&reading.app))
                    {
                        self.add(store, playing, &reading, at);
                    }
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
            }
        }
        let due = self
            .asked
            .is_none_or(|asked| now.saturating_duration_since(asked) >= PACE);
        if due && !playing(store).is_empty() {
            self.asked = Some(now);
            let (outbox, inbox) = mpsc::channel();
            let read = Arc::clone(&self.read);
            std::thread::spawn(move || outbox.send(read()));
            self.pending = Some(inbox);
        }
    }

    /// Le premier relevé d'une session ne compte pas de temps : il n'y a
    /// rien avant lui à quoi le rapporter.
    fn add(&mut self, store: &mut Store, playing: Playing, reading: &Reading, at: Instant) {
        let elapsed_ms = self
            .last
            .as_ref()
            .filter(|last| {
                (last.playing.session, last.playing.started_at)
                    == (playing.session, playing.started_at)
            })
            .map(|last| {
                let gap = at.saturating_duration_since(last.at);
                (gap, playing.active_ms - last.playing.active_ms)
            })
            .filter(|(gap, _)| *gap <= LONGEST_GAP)
            // Des minutes sans action, comptées d'un coup au retour du
            // joueur, datent d'avant le relevé précédent : un ami arrivé
            // depuis n'y était pas.
            .map_or(0, |(gap, active_ms)| {
                active_ms.min(i64::try_from(gap.as_millis()).unwrap_or(i64::MAX))
            });
        match store.add_friends(playing.session, reading, elapsed_ms) {
            Ok(()) => self.last = Some(Last { playing, at }),
            // Le relevé suivant rattrape ce temps.
            Err(e) => report(format!("amis : {e}")),
        }
    }
}

/// Le relevé, fait par un processus à part qui ne dure pas plus de
/// [`TIMEOUT`].
fn read_apart(exe: &Path) -> Option<Reading> {
    let mut command = Command::new(exe);
    command
        .arg(READ_ARG)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Lancé par Steam, l'agent a dans son environnement l'identifiant d'un
    // jeu, que la DLL prendrait pour le sien.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_lowercase().starts_with("steam") {
            command.env_remove(name);
        }
    }
    tdj_platform::spawn::without_console(&mut command);
    let mut child = command
        .spawn()
        .inspect_err(|e| report(format!("amis : lancement du relevé : {e}")))
        .ok()?;
    let mut output = child.stdout.take()?;
    // Lue à part : une longue réponse ne bloque pas le processus, et un
    // processus bloqué ne nous retient pas.
    let text = std::thread::spawn(move || {
        let mut text = String::new();
        output.read_to_string(&mut text).ok().map(|_| text)
    });
    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let text = text.join().ok()??;
    status?.success().then_some(())?;
    serde_json::from_str(&text).ok()?
}

/// Avec [`READ_ARG`] : fait un relevé, l'écrit, et rend le code de sortie.
/// `None` pour tout autre lancement.
pub fn run_reading(args: &[String]) -> Option<ExitCode> {
    if !ENABLED || !args.iter().any(|arg| arg == READ_ARG) {
        return None;
    }
    // L'agent tient aussi ce délai, sauf s'il s'est arrêté entre-temps.
    std::thread::spawn(|| {
        std::thread::sleep(TIMEOUT);
        std::process::exit(1);
    });
    #[cfg(windows)]
    let reading = tdj_platform::windows::read_friends();
    #[cfg(not(windows))]
    let reading: Option<Reading> = None;
    let written = serde_json::to_writer(std::io::stdout(), &reading);
    Some(match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    })
}

#[cfg(test)]
mod tests;
