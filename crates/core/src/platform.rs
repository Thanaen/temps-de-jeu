//! Frontières avec le système (T012, contracts/platform.md).
//!
//! Le cœur ne connaît que ces traits. Chaque OS les implémente dans
//! `tdj-platform` ; les tests utilisent les sources factices de
//! [`crate::testing`].

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::clock::Timestamp;

/// Ce qu'on sait d'un processus du compte courant : rien de plus que ce
/// qu'affiche un gestionnaire de tâches (FR-041, principe IV).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    /// Chemin de l'exécutable sur le système hôte. Pour un processus Wine ou
    /// Proton, celui de l'exécutable Windows, pas celui de `wine64-preloader`.
    pub exe_path: PathBuf,
    /// Heure de création du processus, quand le système la donne : elle date
    /// le début réel d'une session (FR-005) mieux que le sondage.
    pub started_at: Option<Timestamp>,
    /// Linux seulement : identifiant porté par la ligne de commande du
    /// `reaper` de Steam dont descend le processus, jeu natif ou Proton
    /// (FR-057).
    pub steam_app_id: Option<u32>,
    pub runs_under_wine: bool,
}

pub trait ProcessSource {
    /// Processus du compte courant uniquement (FR-055).
    fn snapshot(&mut self) -> Vec<ProcessInfo>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Foreground {
    Process(u32),
    /// Le premier plan n'est pas un processus du compte, ou rien n'a le focus.
    Other,
    /// L'environnement ne permet pas de le savoir : mesure dégradée (FR-056).
    Unknown,
    /// Wayland (research.md R5) : une fenêtre Wayland native a le focus, ou
    /// aucune. Les clients de XWayland, dont voici les pids, ne l'ont donc
    /// pas ; pour les autres programmes, on ne sait pas (FR-056).
    NativeWayland {
        xwayland_clients: Vec<u32>,
    },
}

impl Foreground {
    /// Le programme de ces processus a-t-il le premier plan ? `None` quand on
    /// ne peut pas le savoir.
    pub fn holds(&self, mut pids: impl Iterator<Item = u32>) -> Option<bool> {
        match self {
            Foreground::Process(front) => Some(pids.any(|pid| pid == *front)),
            Foreground::Other => Some(false),
            Foreground::Unknown => None,
            Foreground::NativeWayland { xwayland_clients } => pids
                .any(|pid| xwayland_clients.contains(&pid))
                .then_some(false),
        }
    }

    /// La source voit ce programme : au premier plan, ou client de XWayland.
    /// S'il n'était pas client plus tôt, il n'avait pas encore de fenêtre :
    /// un jeu XWayland qui démarre (research.md R5).
    pub fn shows(&self, mut pids: impl Iterator<Item = u32>) -> bool {
        match self {
            Foreground::Process(front) => pids.any(|pid| pid == *front),
            Foreground::NativeWayland { xwayland_clients } => {
                pids.any(|pid| xwayland_clients.contains(&pid))
            }
            Foreground::Other | Foreground::Unknown => false,
        }
    }
}

pub trait ForegroundSource {
    fn current(&mut self) -> Foreground;
    /// Indice de classement (research.md R8) : la fenêtre au premier plan
    /// couvre son écran. `None` quand on ne peut pas le savoir sans
    /// autorisation.
    fn is_fullscreen(&mut self, pid: u32) -> Option<bool>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastInput {
    At(Timestamp),
    /// Mesure refusée ou impossible : mesure dégradée (FR-056).
    Unavailable,
}

pub trait ActivitySource {
    /// Dernière action au clavier, à la souris ou à la manette (FR-050,
    /// FR-051). Ne lit jamais ce qui a été tapé (FR-042).
    ///
    /// Une même action peut revenir avec une heure qui tremble d'un appel à
    /// l'autre (heure recalculée depuis une durée d'inactivité) : le suivi ne
    /// voit une nouvelle action qu'au-delà de `tracker::ACTION_JITTER`.
    fn last_input(&mut self) -> LastInput;
    /// Ouvre ou ferme l'écoute des manettes, seulement pendant qu'un jeu tourne.
    fn set_gamepads_enabled(&mut self, enabled: bool);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerEvent {
    Suspending,
    Resumed,
}

pub trait PowerEvents {
    /// Événements reçus depuis le dernier appel. Le cœur détecte aussi les
    /// sauts d'horloge (research.md R9).
    fn drain(&mut self) -> Vec<PowerEvent>;
}

/// Source de veille absente (l'OS refuse l'abonnement) : rien à lire, le
/// cœur détecte la veille par les sauts d'horloge.
impl<T: PowerEvents> PowerEvents for Option<T> {
    fn drain(&mut self) -> Vec<PowerEvent> {
        self.as_mut().map(PowerEvents::drain).unwrap_or_default()
    }
}

/// État du démarrage automatique. Sa forme texte (`enabled`,
/// `disabled_by_user`, `not_registered`) est celle du protocole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutostartState {
    Enabled,
    DisabledByUser,
    NotRegistered,
}

pub trait Autostart {
    fn register(&self) -> io::Result<()>;
    /// FR-016 : l'app signale une désactivation, elle ne la défait jamais.
    fn state(&self) -> AutostartState;
}

/// Démarrage automatique indisponible (pas de dossier de configuration) :
/// jamais inscrit, et l'inscription ne fait rien.
impl<T: Autostart> Autostart for Option<T> {
    fn register(&self) -> io::Result<()> {
        self.as_ref().map_or(Ok(()), Autostart::register)
    }

    fn state(&self) -> AutostartState {
        self.as_ref()
            .map_or(AutostartState::NotRegistered, Autostart::state)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// Format des heures d'horloge choisi dans le système : « 20:12 » ou
/// « 8:12 PM » (design-system.md §5). 24 heures à défaut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HourCycle {
    #[default]
    H24,
    H12,
}

impl HourCycle {
    /// D'après un modèle d'heure Unicode (macOS) ou Windows : `h` ou `K`
    /// pour 12 heures, `H` ou `k` pour 24. Le texte entre apostrophes est
    /// littéral. `None` sans heure dans le modèle.
    pub fn of_pattern(pattern: &str) -> Option<HourCycle> {
        let mut quoted = false;
        for c in pattern.chars() {
            match c {
                '\'' => quoted = !quoted,
                _ if quoted => {}
                'h' | 'K' => return Some(HourCycle::H12),
                'H' | 'k' => return Some(HourCycle::H24),
                _ => {}
            }
        }
        None
    }
}

/// Langue retenue quand le système n'en donne aucune.
pub const DEFAULT_LANGUAGE: &str = "en-US";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionalSettings {
    /// Code BCP 47 de la langue de l'OS.
    pub language: String,
    /// Premier jour de la semaine (FR-054) ; lundi à défaut.
    pub first_weekday: Weekday,
    pub hour_cycle: HourCycle,
    pub reduce_motion: bool,
}

pub trait Regional {
    fn current(&self) -> RegionalSettings;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hour_cycle_of_a_time_pattern() {
        // macOS (`dateFormatFromTemplate("j")`) et Windows (`LOCALE_SSHORTTIME`).
        assert_eq!(HourCycle::of_pattern("HH:mm"), Some(HourCycle::H24));
        assert_eq!(HourCycle::of_pattern("h:mm a"), Some(HourCycle::H12));
        assert_eq!(HourCycle::of_pattern("h:mm tt"), Some(HourCycle::H12));
        assert_eq!(HourCycle::of_pattern("tt hh:mm"), Some(HourCycle::H12));
        assert_eq!(HourCycle::of_pattern("H 'h' mm"), Some(HourCycle::H24));
        assert_eq!(HourCycle::of_pattern("K:mm a"), Some(HourCycle::H12));
        assert_eq!(HourCycle::of_pattern("'h' mm"), None);
        assert_eq!(HourCycle::of_pattern(""), None);
    }

    #[test]
    fn a_missing_source_reads_nothing_and_registers_nothing() {
        struct Never;
        impl PowerEvents for Never {
            fn drain(&mut self) -> Vec<PowerEvent> {
                unreachable!()
            }
        }
        impl Autostart for Never {
            fn register(&self) -> io::Result<()> {
                unreachable!()
            }
            fn state(&self) -> AutostartState {
                unreachable!()
            }
        }
        let mut none: Option<Never> = None;
        assert!(none.drain().is_empty());
        assert!(none.register().is_ok());
        assert_eq!(none.state(), AutostartState::NotRegistered);
    }
}
