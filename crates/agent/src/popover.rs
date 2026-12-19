//! Le popover au clic sur l'icône (T049), sous Windows et macOS : l'agent
//! lance `temps-de-jeu --popover` près de l'icône et lui tient l'entrée
//! standard ouverte. Un second clic la ferme, ce qui ferme le popover.
//!
//! Le popover écrit [`SHOWN`] quand il est à l'écran : l'agent mesure ainsi
//! son délai d'apparition. Deux ouvertures de suite au-delà de [`SLOW`], ou
//! ratées, et le clic principal montre le menu natif à la place
//! (research.md R2). Une heure plus tard, le popover a une nouvelle chance :
//! la lenteur venait peut-être d'une sortie de veille ou d'un antivirus.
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

/// Durée du repli sur le menu natif, comptée depuis la dernière ouverture
/// lente ou ratée. L'horloge est monotone : sous macOS, la veille n'y compte
/// pas.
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
    /// Le popover `id` est à l'écran depuis `at`, `after` son lancement.
    Shown {
        id: u64,
        after: Duration,
        at: Instant,
    },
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

/// Une ouverture au-delà de [`SLOW`], que [`Launcher`] note au journal : le
/// seul délai mesuré sur le matériel des utilisateurs (docs/perf/popover.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slow {
    Late(Duration),
    NeverShown,
}

/// L'état du popover, sans processus : ce que décident chaque clic et chaque
/// rapport.
#[derive(Debug, Default)]
pub struct Popovers {
    last: Last,
    next_id: u64,
    speed: Speed,
}

/// Comment s'ouvrent les derniers popovers.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Speed {
    #[default]
    Quick,
    /// Une ouverture lente ou ratée : elle peut venir d'un disque encore
    /// froid, le popover reste.
    OneSlow,
    /// Deux de suite ou plus : le menu natif remplace le popover pendant
    /// [`RETRY_AFTER`] depuis `since`, la dernière.
    Native { since: Instant },
}

impl Speed {
    fn after_slow(self, at: Instant) -> Speed {
        match self {
            Speed::Quick => Speed::OneSlow,
            Speed::OneSlow | Speed::Native { .. } => Speed::Native { since: at },
        }
    }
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

    /// Rend l'ouverture lente que l'événement révèle, s'il y en a une.
    pub fn report(&mut self, event: Report) -> Option<Slow> {
        match event {
            Report::Shown { after, at, .. } => {
                if after > SLOW {
                    self.speed = self.speed.after_slow(at);
                    Some(Slow::Late(after))
                } else {
                    self.speed = Speed::Quick;
                    None
                }
            }
            Report::Exited { id, at, shown } => {
                if matches!(self.last, Last::Open { id: open, .. } if open == id) {
                    self.last = Last::Closed { at };
                }
                // Fermé sans jamais être à l'écran : planté, ou trop lent.
                if shown {
                    return None;
                }
                self.speed = self.speed.after_slow(at);
                Some(Slow::NeverShown)
            }
        }
    }

    /// Le clic principal doit montrer le menu natif à `now`.
    pub fn native(&self, now: Instant) -> bool {
        matches!(self.speed, Speed::Native { since } if now.saturating_duration_since(since) < RETRY_AFTER)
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
                        // Déjà noté au journal, avec sa cause.
                        let _ = self.state.report(Report::Exited {
                            id,
                            at,
                            shown: false,
                        });
                    }
                }
            }
        }
    }

    pub fn report(&mut self, event: Report) {
        match self.state.report(event) {
            None => {}
            Some(Slow::Late(after)) => report(format!(
                "popover à l'écran en {} ms (seuil {} ms)",
                after.as_millis(),
                SLOW.as_millis()
            )),
            Some(Slow::NeverShown) => report("popover fermé sans être venu à l'écran"),
        }
    }

    /// Voir [`Popovers::native`]. Sans exécutable connu, chaque ouverture
    /// raterait : le menu natif d'emblée.
    pub fn native(&self) -> bool {
        self.exe.is_none() || self.state.native(Instant::now())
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
                let at = Instant::now();
                let after = at.saturating_duration_since(started);
                reports.post(Event::Report(Report::Shown { id, after, at }));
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
