//! Le popover au clic sur l'icône (T049), sous Windows et macOS : l'agent
//! lance `temps-de-jeu --popover` près de l'icône et lui tient l'entrée
//! standard ouverte. Un second clic la ferme, ce qui ferme le popover.
//!
//! Le popover écrit une ligne quand il est à l'écran : l'agent mesure ainsi
//! son délai d'apparition. Deux ouvertures de suite au-delà de [`SLOW`], et
//! le clic principal montre le menu natif à la place (research.md R2).

use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tdj_platform::spawn::{ANCHOR_ARG, PLAYING_ARG, POPOVER_ARG};

use crate::report;

/// Délai d'apparition acceptable (research.md R2).
pub const SLOW: Duration = Duration::from_millis(300);

/// Ouvertures lentes de suite après lesquelles le menu natif remplace le
/// popover : une seule peut venir d'un disque encore froid.
const SLOW_IN_A_ROW: u32 = 2;

/// Un clic qui suit de si près la fermeture du popover est celui qui l'a
/// fermé : sous Windows, appuyer sur la barre des tâches lui retire le focus
/// avant que le clic n'arrive à l'agent.
const SAME_CLICK: Duration = Duration::from_millis(500);

/// Un écran, en pixels physiques, et son échelle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// L'icône en pixels logiques de l'écran qui la porte, ceux du popover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Anchor {
    /// L'icône que `tray-icon` donne en pixels physiques (`x`, `y`,
    /// `width`, `height`), ramenée à l'échelle de l'écran qui contient son
    /// centre ; sans écran trouvé, l'échelle 1.
    pub fn of(x: f64, y: f64, width: f64, height: f64, monitors: &[Monitor]) -> Anchor {
        let (cx, cy) = (x + width / 2., y + height / 2.);
        let scale = monitors
            .iter()
            .find(|m| cx >= m.x && cx < m.x + m.width && cy >= m.y && cy < m.y + m.height)
            .map_or(1., |m| m.scale);
        Anchor {
            x: x / scale,
            y: y / scale,
            width: width / scale,
            height: height / scale,
        }
    }

    /// L'argument que lit le popover.
    pub fn arg(&self) -> String {
        format!("{},{},{},{}", self.x, self.y, self.width, self.height)
    }
}

/// Ce que fait un clic sur l'icône.
#[derive(Debug, PartialEq, Eq)]
pub enum Click {
    Open,
    Close,
    /// Le clic a déjà fermé le popover en lui retirant le focus.
    Nothing,
}

/// `shown` : le popover lancé au dernier clic, s'il y en a un, avec l'heure
/// où il s'est fermé de lui-même, s'il l'a fait.
pub fn click(shown: Option<Option<Instant>>, now: Instant) -> Click {
    match shown {
        None => Click::Open,
        Some(None) => Click::Close,
        Some(Some(exited)) if now.saturating_duration_since(exited) < SAME_CLICK => Click::Nothing,
        Some(Some(_)) => Click::Open,
    }
}

/// Le popover lancé au dernier clic.
struct Shown {
    /// La fermer ferme le popover.
    _stdin: ChildStdin,
    /// Il s'est fermé de lui-même, à cette heure.
    exited: Arc<Mutex<Option<Instant>>>,
}

#[derive(Default)]
pub struct Popover {
    shown: Option<Shown>,
    /// Ouvertures lentes de suite, tous popovers confondus.
    slow: Arc<AtomicU32>,
}

impl Popover {
    /// Ouvre ou ferme le popover au clic. `exe` : l'exécutable de l'app.
    pub fn click(&mut self, exe: &Path, anchor: Anchor, playing: bool, now: Instant) {
        let shown = self.shown.take().map(|shown| *lock(&shown.exited));
        if click(shown, now) == Click::Open {
            match self.spawn(exe, anchor, playing) {
                Ok(shown) => self.shown = Some(shown),
                Err(e) => report(format!("ouverture du popover : {e}")),
            }
        }
    }

    /// Les ouvertures sont trop lentes : le menu natif prend la place.
    pub fn too_slow(&self) -> bool {
        self.slow.load(Ordering::Relaxed) >= SLOW_IN_A_ROW
    }

    fn spawn(&self, exe: &Path, anchor: Anchor, playing: bool) -> std::io::Result<Shown> {
        let mut command = Command::new(exe);
        command
            .args([POPOVER_ARG, ANCHOR_ARG, &anchor.arg()])
            .args(playing.then_some(PLAYING_ARG))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let started = Instant::now();
        let mut child = tdj_platform::spawn::spawn_attached(&mut command)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            unreachable!("entrée et sortie demandées en tubes");
        };
        let exited = Arc::new(Mutex::new(None));
        let (slow, done) = (Arc::clone(&self.slow), Arc::clone(&exited));
        std::thread::spawn(move || {
            let mut line = String::new();
            if BufReader::new(stdout)
                .read_line(&mut line)
                .is_ok_and(|n| n > 0)
            {
                if started.elapsed() > SLOW {
                    slow.fetch_add(1, Ordering::Relaxed);
                } else {
                    slow.store(0, Ordering::Relaxed);
                }
            }
            let _ = child.wait();
            *lock(&done) = Some(Instant::now());
        });
        Ok(Shown {
            _stdin: stdin,
            exited,
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
