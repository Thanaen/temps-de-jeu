//! Cœur de Temps de Jeu.
//!
//! Ce crate ne dépend ni de l'interface ni du système : il se teste sans
//! fenêtre et tourne sans elle (constitution, contraintes techniques).

pub mod clock;
pub mod model;
pub mod platform;
pub mod protocol;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod tracker;
pub mod undo;
