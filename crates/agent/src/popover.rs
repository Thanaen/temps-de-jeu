//! Le popover au clic sur l'icône (T049), sous Windows et macOS : l'agent
//! lance `temps-de-jeu --popover` près de l'icône et lui tient l'entrée
//! standard ouverte. Un second clic la ferme, ce qui ferme le popover.
//!
//! Le popover écrit [`SHOWN`] quand il est à l'écran : l'agent mesure ainsi
//! son délai d'apparition. Deux ouvertures de suite au-delà de [`SLOW`], ou
//! ratées, et le clic principal montre le menu natif à la place
//! (research.md R2). Une heure plus tard, le popover a une nouvelle chance :
//! la lenteur venait peut-être d'un réveil ou d'un antivirus.
//!
//! Tout l'état vit sur le fil de la boucle ([`Popovers`]) ; les fils qui
//! suivent chaque popover lui rapportent par sa file ([`Report`]).

use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
use tdj_platform::popover::Rect;
use tdj_platform::popover::{PopoverArgs, SHOWN};

use crate::inbox::Doorbell;
use crate::report;

/// Délai d'apparition acceptable (research.md R2).
pub const SLOW: Duration = Duration::from_millis(300);

/// Ouvertures lentes ou ratées de suite après lesquelles le menu natif
/// remplace le popover : une seule peut venir d'un disque encore froid.
const SLOW_IN_A_ROW: u32 = 2;

/// Durée du repli sur le menu natif avant que le popover ne soit retenté.
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

/// Un clic qui suit de si près l'ouverture ou la fermeture du popover en
/// fait partie : le second relâcher d'un double-clic, ou le clic qui lui a
/// retiré le focus (sous Windows, appuyer sur la barre des tâches le fait
/// avant que le clic n'arrive à l'agent).
const SAME_CLICK: Duration = Duration::from_millis(500);

/// Ce qui arrive à la file du popover.
#[derive(Debug)]
pub enum Event {
    /// Clic principal sur l'icône, à cet endroit, en pixels physiques.
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    Click(tray_icon::Rect),
    Report(Report),
}

/// Ce que le fil qui suit un popover rapporte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    /// Le popover `id` est à l'écran, `after` son lancement.
    Shown { id: u64, after: Duration },
    /// Le popover `id` s'est fermé à `at`, en ayant été à l'écran ou non.
    Exited { id: u64, at: Instant, shown: bool },
}

/// Ce que fait un clic sur l'icône.
#[derive(Debug, PartialEq, Eq)]
pub enum Click {
    Open(u64),
    Close,
    Nothing,
}

#[derive(Debug, Default)]
enum Last {
    #[default]
    None,
    Open {
        id: u64,
        at: Instant,
    },
    Closed {
        at: Instant,
    },
}

/// L'état du popover, sans processus : ce que décident chaque clic et chaque
/// rapport.
#[derive(Debug, Default)]
pub struct Popovers {
    last: Last,
    next_id: u64,
    /// Ouvertures lentes ou ratées de suite.
    slow: u32,
    /// Depuis quand le menu natif remplace le popover : depuis la dernière
    /// ouverture lente ou ratée de la série.
    native_since: Option<Instant>,
}

impl Popovers {
    pub fn click(&mut self, now: Instant) -> Click {
        let recent = |at: Instant| now.saturating_duration_since(at) < SAME_CLICK;
        match std::mem::take(&mut self.last) {
            Last::Open { id, at } if recent(at) => {
                self.last = Last::Open { id, at };
                Click::Nothing
            }
            Last::Open { .. } => {
                self.last = Last::Closed { at: now };
                Click::Close
            }
            Last::Closed { at } if recent(at) => {
                self.last = Last::Closed { at };
                Click::Nothing
            }
            Last::None | Last::Closed { .. } => {
                let id = self.next_id;
                self.next_id += 1;
                self.last = Last::Open { id, at: now };
                Click::Open(id)
            }
        }
    }

    /// `now` : quand le rapport arrive.
    pub fn report(&mut self, report: Report, now: Instant) {
        match report {
            Report::Shown { after, .. } => {
                self.slow = if after > SLOW { self.slow + 1 } else { 0 };
            }
            Report::Exited { id, at, shown } => {
                if matches!(self.last, Last::Open { id: open, .. } if open == id) {
                    self.last = Last::Closed { at };
                }
                // Fermé sans jamais être à l'écran : planté, ou trop lent.
                if !shown {
                    self.slow += 1;
                }
            }
        }
        self.native_since = match self.slow {
            0 => None,
            n if n >= SLOW_IN_A_ROW => Some(now),
            _ => self.native_since,
        };
    }

    /// Le clic principal doit montrer le menu natif à `now`.
    pub fn native(&self, now: Instant) -> bool {
        self.native_since
            .is_some_and(|since| now.saturating_duration_since(since) < RETRY_AFTER)
    }
}

/// Les popovers lancés : l'état, l'entrée du dernier, et la file où leurs
/// fils rapportent.
pub struct Launcher {
    /// L'exécutable de l'app ; sans lui, chaque ouverture rate.
    exe: Option<PathBuf>,
    state: Popovers,
    /// La fermer ferme le popover.
    stdin: Option<ChildStdin>,
    reports: Doorbell<Event>,
}

impl Launcher {
    pub fn new(exe: Option<PathBuf>, reports: Doorbell<Event>) -> Launcher {
        Launcher {
            exe,
            state: Popovers::default(),
            stdin: None,
            reports,
        }
    }

    /// Ouvre ou ferme le popover au clic.
    pub fn click(&mut self, args: PopoverArgs, now: Instant) {
        match self.state.click(now) {
            Click::Nothing => {}
            Click::Close => self.stdin = None,
            Click::Open(id) => {
                let spawned = match &self.exe {
                    Some(exe) => self.spawn(exe, args, id),
                    None => Err(std::io::Error::other("exécutable de l'app inconnu")),
                };
                match spawned {
                    Ok(stdin) => self.stdin = Some(stdin),
                    Err(e) => {
                        report(format!("ouverture du popover : {e}"));
                        let at = Instant::now();
                        self.state.report(
                            Report::Exited {
                                id,
                                at,
                                shown: false,
                            },
                            at,
                        );
                    }
                }
            }
        }
    }

    pub fn report(&mut self, report: Report) {
        self.state.report(report, Instant::now());
    }

    /// Voir [`Popovers::native`].
    pub fn native(&self) -> bool {
        self.state.native(Instant::now())
    }

    fn spawn(&self, exe: &Path, args: PopoverArgs, id: u64) -> std::io::Result<ChildStdin> {
        let mut command = Command::new(exe);
        command
            .args(args.to_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let started = Instant::now();
        let mut child = tdj_platform::spawn::spawn_attached(&mut command)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            unreachable!("entrée et sortie demandées en tubes");
        };
        let reports = self.reports.clone();
        std::thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            let mut line = String::new();
            let shown = stdout.read_line(&mut line).is_ok() && line.trim_end() == SHOWN;
            if shown {
                let after = started.elapsed();
                reports.post(Event::Report(Report::Shown { id, after }));
            }
            // La suite de la sortie est lue jusqu'au bout sur un autre fil :
            // fermée, elle ferait échouer une écriture du popover ; attendue
            // ici, elle retiendrait le rapport de fermeture tant qu'une app
            // ouverte depuis le popover en garde une copie (Windows).
            std::thread::spawn(move || std::io::copy(&mut stdout, &mut std::io::sink()));
            let _ = child.wait();
            let at = Instant::now();
            reports.post(Event::Report(Report::Exited { id, at, shown }));
        });
        Ok(stdin)
    }
}

/// Un écran, en pixels physiques du bureau, et son échelle (Windows).
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Monitor {
    frame: Rect,
    scale: f64,
}

/// L'icône que `tray-icon` donne en pixels physiques du bureau, en pixels
/// logiques à l'échelle de l'écran qui contient son centre, ceux de GPUI
/// sous Windows. Sans écran trouvé, l'échelle 1. (Sous macOS, l'agent lit
/// la place de l'icône à AppKit : `tdj_platform::macos::status_item_anchor`.)
#[cfg(any(windows, test))]
fn anchor(icon: Rect, monitors: &[Monitor]) -> Rect {
    let (cx, cy) = (icon.x + icon.width / 2., icon.y + icon.height / 2.);
    let scale = monitors
        .iter()
        .find(|m| {
            let f = m.frame;
            cx >= f.x && cx < f.x + f.width && cy >= f.y && cy < f.y + f.height
        })
        .map_or(1., |m| m.scale);
    Rect {
        x: icon.x / scale,
        y: icon.y / scale,
        width: icon.width / scale,
        height: icon.height / scale,
    }
}

/// L'icône cliquée, que `tray-icon` donne en pixels physiques, dans le
/// repère de GPUI (Windows).
#[cfg(windows)]
pub fn desktop_anchor(
    icon: tray_icon::Rect,
    monitors: impl Iterator<Item = tao::monitor::MonitorHandle>,
) -> tdj_platform::popover::Anchor {
    let monitors: Vec<Monitor> = monitors
        .map(|m| Monitor {
            frame: Rect {
                x: f64::from(m.position().x),
                y: f64::from(m.position().y),
                width: f64::from(m.size().width),
                height: f64::from(m.size().height),
            },
            scale: m.scale_factor(),
        })
        .collect();
    let icon = Rect {
        x: icon.position.x,
        y: icon.position.y,
        width: f64::from(icon.size.width),
        height: f64::from(icon.size.height),
    };
    tdj_platform::popover::Anchor::Desktop(anchor(icon, &monitors))
}

#[cfg(test)]
mod tests;
