//! Build perso du mainteneur (docs/perso.md) : l'agent se met à jour seul
//! depuis un dépôt GitHub privé. Compilé seulement avec la fonction `perso`,
//! éteinte dans les builds publics (FR-030) ; sans elle, [`SelfUpdate`] n'a
//! aucune valeur et l'agent ne voit pas la différence.

#[cfg(feature = "perso")]
mod channel;
#[cfg(feature = "perso")]
pub use channel::{SelfUpdate, bind};

#[cfg(not(feature = "perso"))]
pub use off::{SelfUpdate, bind};

#[cfg(not(feature = "perso"))]
mod off {
    use std::time::Instant;

    use tdj_platform::ipc::{BindError, Endpoint, Server};

    /// Sans valeur hors du build perso.
    pub enum SelfUpdate {}

    impl SelfUpdate {
        pub fn load() -> Option<SelfUpdate> {
            None
        }

        pub fn poll(&mut self, _online: bool, _now: Instant) {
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
}
