//! Cœur de Temps de Jeu.
//!
//! Ce crate ne dépend ni de l'interface ni du système : il se teste sans
//! fenêtre et tourne sans elle (constitution, contraintes techniques).

/// La version de l'app : celle que la publication donne à la compilation
/// (`TDJ_VERSION`, scripts/release.sh), sinon celle du dépôt.
pub const VERSION: &str = match option_env!("TDJ_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub mod classify;
pub mod clock;
pub mod format;
pub mod friends;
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
