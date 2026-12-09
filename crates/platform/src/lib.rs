//! Ce qui touche au système (plan, `tdj-platform`).
//!
//! Le socket local entre l'agent et l'interface ([`ipc`], research.md R12),
//! le lancement de l'agent ([`spawn`]), et les implémentations des traits de
//! `tdj_core::platform`, un module par OS.

pub mod ipc;
pub mod popover;
#[cfg(target_os = "macos")]
pub mod processes;
pub mod spawn;

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod gamepads;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

/// Réglages du système courant : langue, premier jour de la semaine et
/// mouvement réduit (FR-015, FR-054, research.md R13). Chaque appel les lit à
/// nouveau ; sous Linux, la lecture ouvre une connexion D-Bus et peut attendre
/// la réponse du portail.
pub fn regional_settings() -> tdj_core::platform::RegionalSettings {
    use tdj_core::platform::Regional as _;
    #[cfg(target_os = "linux")]
    return linux::LinuxRegional::default().current();
    #[cfg(target_os = "macos")]
    return macos::MacRegional.current();
    #[cfg(windows)]
    return windows::WindowsRegional.current();
}

/// Règles des adaptateurs Linux sans appel système : testées sur les trois
/// OS.
#[cfg(any(target_os = "linux", test))]
mod linux_rules;
/// Règles des adaptateurs macOS sans appel système : testées sur les trois
/// OS.
#[cfg(any(target_os = "macos", test))]
mod macos_rules;
/// Règles des adaptateurs Windows sans appel système : testées sur les trois
/// OS.
#[cfg(any(windows, test))]
mod windows_rules;

/// Un `fork` copie les descripteurs du processus de test jusqu'à son `exec` :
/// pendant ce temps, un verrou `flock` qu'un autre test vient de relâcher
/// reste tenu. Les tests qui lancent un processus passent par `spawn`
/// (lecture) ; celui qui fait se disputer le verrou de l'IPC prend
/// `FORKS` en écriture.
#[cfg(all(test, unix))]
pub(crate) mod test_forks {
    use std::sync::RwLock;

    pub(crate) static FORKS: RwLock<()> = RwLock::new(());

    #[cfg(target_os = "linux")]
    pub(crate) fn spawn(
        command: &mut std::process::Command,
    ) -> std::io::Result<std::process::Child> {
        let _forking = FORKS
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        command.spawn()
    }
}
