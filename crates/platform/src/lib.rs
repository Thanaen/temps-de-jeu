//! Ce qui touche au système (plan, `tdj-platform`).
//!
//! Pour l'instant : le socket local entre l'agent et l'interface
//! ([`ipc`], research.md R12) et le lancement de l'agent ([`spawn`]). Les
//! implémentations des traits de `tdj_core::platform` viendront ici, un module
//! par OS.

pub mod ipc;
pub mod spawn;
