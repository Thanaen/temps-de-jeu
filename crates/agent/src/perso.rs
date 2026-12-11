//! Build perso du mainteneur (docs/perso.md) : l'agent se met à jour seul
//! depuis un dépôt GitHub privé, et y envoie chaque jour ses données et les
//! retours écrits dans l'app. Compilé seulement avec la fonction `perso`,
//! éteinte dans les builds publics (FR-030) ; sans elle, [`Perso`] n'a aucune
//! valeur et l'agent ne voit pas la différence.

#[cfg(feature = "perso")]
mod channel;
#[cfg(feature = "perso")]
mod reports;
#[cfg(feature = "perso")]
mod update;
#[cfg(feature = "perso")]
pub use channel::{Perso, log};
#[cfg(feature = "perso")]
pub use update::bind;

#[cfg(not(feature = "perso"))]
pub use off::{Perso, bind, log};

#[cfg(not(feature = "perso"))]
mod off {
    use std::time::Instant;

    use tdj_platform::ipc::{BindError, Endpoint, Server};
    use tdj_store::Store;

    /// Sans valeur hors du build perso.
    pub enum Perso {}

    impl Perso {
        pub fn load() -> Option<Perso> {
            None
        }

        pub fn poll(&mut self, _store: &Store, _online: bool, _now: Instant) {
            match *self {}
        }

        pub fn set_online(&self, _online: bool) {
            match *self {}
        }

        pub fn restart(&mut self, _idle: impl FnOnce() -> bool) -> bool {
            match *self {}
        }
    }

    pub fn bind(endpoint: &Endpoint) -> Result<Server, BindError> {
        Server::bind(endpoint)
    }

    pub fn log(_line: &dyn std::fmt::Display) {}
}
