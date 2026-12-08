//! Ce qui touche au système (plan, `tdj-platform`).
//!
//! Le socket local entre l'agent et l'interface ([`ipc`], research.md R12),
//! le lancement de l'agent ([`spawn`]), et les implémentations des traits de
//! `tdj_core::platform`, un module par OS.

pub mod ipc;
#[cfg(not(windows))]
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
