//! Serveur X : fenêtre active, plein écran et inactivité (research.md R5,
//! R6), par `x11rb`. Une connexion par source, ouverte au premier besoin et
//! rouverte au sondage suivant si le serveur a été perdu.

use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::screensaver::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    pub(super) Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
    }
}

/// Ce qui est au premier plan selon le gestionnaire de fenêtres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Active {
    /// Serveur X injoignable.
    Unknown,
    /// Aucune fenêtre active, ou une fenêtre sans programme connu.
    Nothing,
    /// Aucun gestionnaire de fenêtres ne tient `_NET_ACTIVE_WINDOW`.
    Unmanaged,
    Window {
        id: Window,
        pid: u32,
    },
}

#[derive(Debug)]
pub(super) struct X11 {
    pub(super) conn: RustConnection,
    pub(super) root: Window,
    pub(super) atoms: Atoms,
}

impl X11 {
    /// `display` : `None` pour celui de l'environnement (`DISPLAY`). Trois
    /// essais : un serveur occupé peut refuser une connexion.
    fn connect(display: Option<&str>) -> Option<X11> {
        let (conn, screen) = (0..3).find_map(|_| x11rb::connect(display).ok())?;
        let root = conn.setup().roots.get(screen)?.root;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        Some(X11 { conn, root, atoms })
    }

    fn property(&self, window: Window, name: u32, kind: AtomEnum, len: u32) -> Option<Vec<u32>> {
        let reply = self
            .conn
            .get_property(false, window, name, kind, 0, len)
            .ok()?
            .reply()
            .ok()?;
        Some(reply.value32().map(Iterator::collect).unwrap_or_default())
    }

    /// Fenêtre active (`_NET_ACTIVE_WINDOW` de la racine, tenu à jour par le
    /// gestionnaire de fenêtres) et pid du programme qui l'a ouverte.
    fn active(&self) -> Active {
        let Some(root) = self.property(
            self.root,
            self.atoms._NET_ACTIVE_WINDOW,
            AtomEnum::WINDOW,
            1,
        ) else {
            return Active::Unknown;
        };
        // Propriété absente (pas de valeur, pas même 0).
        let Some(id) = root.first().copied() else {
            return Active::Unmanaged;
        };
        if id == 0 {
            return Active::Nothing;
        }
        // Une fenêtre fermée entre les deux lectures rend une erreur X : rien
        // au premier plan.
        let Some(wm_pid) = self.property(id, self.atoms._NET_WM_PID, AtomEnum::CARDINAL, 1) else {
            return Active::Nothing;
        };
        // X-Resource répond d'après l'identifiant seul, même pour une fenêtre
        // détruite : on ne le consulte qu'après la lecture ci-dessus.
        match self.client_pid(id).or(wm_pid.first().copied()) {
            Some(pid) if pid > 0 => Active::Window { id, pid },
            _ => Active::Nothing,
        }
    }

    /// Pid du client X qui possède `window`, vu par le serveur (extension
    /// X-Resource, `SO_PEERCRED`). `_NET_WM_PID` est le `getpid()` du client :
    /// dans un espace de noms de pid (Flatpak), il ne correspond à aucun
    /// processus de l'hôte. `None` pour un client distant ou un serveur sans
    /// X-Resource 1.2 : on se rabat alors sur `_NET_WM_PID`.
    fn client_pid(&self, window: Window) -> Option<u32> {
        self.local_pids(window)?.first().copied()
    }

    fn local_pids(&self, client: u32) -> Option<Vec<u32>> {
        let spec = ClientIdSpec {
            client,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        };
        let reply = self.conn.res_query_client_ids(&[spec]).ok()?.reply().ok()?;
        Some(
            reply
                .ids
                .iter()
                .filter(|id| id.spec.mask == ClientIdMask::LOCAL_CLIENT_PID)
                .filter_map(|id| id.value.first().copied())
                .collect(),
        )
    }

    /// `_NET_WM_STATE_FULLSCREEN`, que pose le gestionnaire de fenêtres.
    fn fullscreen(&self, window: Window) -> Option<bool> {
        let state = self.property(window, self.atoms._NET_WM_STATE, AtomEnum::ATOM, 64)?;
        Some(state.contains(&self.atoms._NET_WM_STATE_FULLSCREEN))
    }

    /// Millisecondes depuis la dernière action (extension MIT-SCREEN-SAVER).
    fn idle_ms(&self) -> Option<u32> {
        let info = self
            .conn
            .screensaver_query_info(self.root)
            .ok()?
            .reply()
            .ok()?;
        Some(info.ms_since_user_input)
    }
}

/// Une connexion au serveur X, rouverte après une perte (serveur relancé).
#[derive(Debug, Default)]
pub(super) struct X11Link {
    display: Option<String>,
    x11: Option<X11>,
}

impl X11Link {
    #[cfg(test)]
    pub(super) fn new(display: Option<String>) -> X11Link {
        X11Link { display, x11: None }
    }

    fn get(&mut self) -> Option<&X11> {
        if self.x11.is_none() {
            self.x11 = X11::connect(self.display.as_deref());
        }
        self.x11.as_ref()
    }

    /// Une réponse manquante oublie la connexion : la suivante est rouverte.
    fn ask<T>(&mut self, question: impl FnOnce(&X11) -> Option<T>) -> Option<T> {
        let answer = question(self.get()?);
        if answer.is_none() {
            self.x11 = None;
        }
        answer
    }

    pub(super) fn active(&mut self) -> Active {
        let Some(x11) = self.get() else {
            return Active::Unknown;
        };
        let active = x11.active();
        if active == Active::Unknown {
            self.x11 = None;
        }
        active
    }

    pub(super) fn is_open(&self) -> bool {
        self.x11.is_some()
    }

    /// Pids des clients locaux du serveur, vus comme par
    /// [`X11::client_pid`].
    pub(super) fn client_pids(&mut self) -> Option<Vec<u32>> {
        // Le client 0 désigne tous les clients.
        self.ask(|x11| x11.local_pids(0))
    }

    pub(super) fn fullscreen(&mut self, window: Window) -> Option<bool> {
        self.get()?.fullscreen(window)
    }

    pub(super) fn idle_ms(&mut self) -> Option<u32> {
        self.ask(X11::idle_ms)
    }

    /// Le serveur a l'extension MIT-SCREEN-SAVER.
    pub(super) fn has_screensaver(&mut self) -> bool {
        self.get()
            .and_then(|x11| {
                x11.conn
                    .extension_information(screensaver::X11_EXTENSION_NAME)
                    .ok()
            })
            .flatten()
            .is_some()
    }

    #[cfg(test)]
    pub(super) fn connected(&mut self) -> Option<&X11> {
        self.get()
    }
}
