//! Cœur de Temps de Jeu.
//!
//! Ce crate ne dépend ni de l'interface ni du système : il se teste sans
//! fenêtre et tourne sans elle (constitution, contraintes techniques).

pub mod classify;
pub mod clock;
pub mod format;
pub mod identity;
pub mod launcher;
pub mod logo;
pub mod model;
pub mod path;
pub mod platform;
pub mod protocol;
pub mod raster;
pub mod stats;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod tint;
pub mod tracker;
pub mod undo;
pub mod week;
