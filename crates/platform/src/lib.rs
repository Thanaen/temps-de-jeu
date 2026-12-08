//! Ce qui touche au système (plan, `tdj-platform`).
//!
//! Le socket local entre l'agent et l'interface ([`ipc`], research.md R12),
//! le lancement de l'agent ([`spawn`]), et les implémentations des traits de
//! `tdj_core::platform` : les processus ([`processes`]), communs aux trois
//! OS, puis un module par OS.

pub mod ipc;
pub mod processes;
pub mod spawn;

#[cfg(windows)]
pub mod windows;

/// Les règles des adaptateurs Windows ne dépendent pas du système : leurs
/// tests tournent aussi ailleurs.
#[cfg(all(test, not(windows)))]
#[path = "windows/rules.rs"]
mod windows_rules;
