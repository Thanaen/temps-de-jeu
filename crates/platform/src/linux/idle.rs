//! Inactivité au clavier et à la souris sous Linux (research.md R6), par
//! la première source qui répond :
//! - X11 : extension MIT-SCREEN-SAVER du serveur ;
//! - Wayland : `ext-idle-notify-v1` version 2, notification « entrée seule »
//!   qui ignore les inhibitions (un jeu empêche toujours la mise en veille de
//!   l'écran : la version 1 ne verrait jamais d'inactivité pendant une
//!   partie) ;
//! - hors X11, par D-Bus : Mutter (GNOME), puis `org.freedesktop.ScreenSaver`
//!   (KDE).

use tdj_core::clock::Timestamp;
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1, ext_idle_notifier_v1,
};

use super::dbus;
use super::x11::X11Link;
use crate::linux_rules::{IdleNotice, Session};

/// Délai après lequel le compositeur annonce l'inactivité. La dernière
/// action en est datée, à partir du sondage qui lit l'annonce (5 s de retard
/// au plus) : loin du seuil de 5 min.
const NOTIFY_TIMEOUT_MS: u32 = 10_000;

/// Une source d'inactivité sur le bus de session.
#[derive(Debug)]
pub(super) struct DbusIdle {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
    method: &'static str,
    /// Millisecondes d'inactivité dans la réponse.
    read: fn(&zbus::Message) -> Option<u64>,
}

/// Dans l'ordre où on les essaie.
const DBUS_SOURCES: [DbusIdle; 2] = [
    DbusIdle {
        name: "org.gnome.Mutter.IdleMonitor",
        path: "/org/gnome/Mutter/IdleMonitor/Core",
        interface: "org.gnome.Mutter.IdleMonitor",
        method: "GetIdletime",
        read: |reply| reply.body().deserialize::<u64>().ok(),
    },
    // KDE répond en millisecondes, et non en secondes comme le dit la
    // spécification (bogue KDE 313571, fermé sans correction).
    DbusIdle {
        name: "org.freedesktop.ScreenSaver",
        path: "/ScreenSaver",
        interface: "org.freedesktop.ScreenSaver",
        method: "GetSessionIdleTime",
        read: |reply| reply.body().deserialize::<u32>().ok().map(u64::from),
    },
];

#[derive(Debug)]
pub(super) enum Idle {
    X11(Box<X11Link>),
    Notify(Box<WaylandIdle>),
    DBus(zbus::Connection, &'static DbusIdle),
    /// Mesure impossible : FR-056.
    None,
}

impl Idle {
    /// La première source qui répond. `bus` n'est demandé que hors X11.
    pub(super) fn probe(
        session: Session,
        now: Timestamp,
        x11: X11Link,
        bus: impl FnOnce() -> Option<zbus::Connection>,
    ) -> Idle {
        if session == Session::X11 {
            let mut x11 = x11;
            return if x11.has_screensaver() {
                Idle::X11(Box::new(x11))
            } else {
                Idle::None
            };
        }
        if session == Session::Wayland
            && let Some(wayland) = WaylandIdle::new()
        {
            return Idle::Notify(Box::new(wayland));
        }
        let Some(bus) = bus() else {
            return Idle::None;
        };
        DBUS_SOURCES
            .iter()
            // Un service absent mais activable (xfce4-screensaver sous Sway)
            // n'est pas lancé pour rien.
            .filter(|source| dbus::has_owner(&bus, source.name))
            .map(|source| Idle::DBus(bus.clone(), source))
            .find_map(|mut idle| idle.last_input(now).is_some().then_some(idle))
            .unwrap_or(Idle::None)
    }

    /// `None` si la source ne répond plus (bureau relancé) : mesure dégradée
    /// pour ce sondage.
    pub(super) fn last_input(&mut self, now: Timestamp) -> Option<Timestamp> {
        let idle_ms = match self {
            Idle::X11(x11) => u64::from(x11.idle_ms()?),
            Idle::Notify(wayland) => return wayland.last_input(now),
            Idle::DBus(bus, source) => (source.read)(&dbus::call(
                bus,
                source.name,
                source.path,
                source.interface,
                source.method,
                &(),
            )?)?,
            Idle::None => return None,
        };
        let idle_ms = i64::try_from(idle_ms).ok()?;
        Some(Timestamp(now.0.saturating_sub(idle_ms)))
    }
}

/// Notification « entrée seule » de `ext-idle-notify-v1`, lue sans attendre
/// à chaque sondage.
pub(super) struct WaylandIdle {
    conn: Connection,
    queue: EventQueue<Notices>,
    notices: Notices,
    notice: IdleNotice,
    _notification: ext_idle_notification_v1::ExtIdleNotificationV1,
}

impl std::fmt::Debug for WaylandIdle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WaylandIdle")
            .field("notice", &self.notice)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
enum Announce {
    Idled,
    Resumed,
}

/// Annonces reçues depuis le sondage précédent, dans l'ordre : une reprise
/// suivie d'une nouvelle inactivité date celle-ci de nouveau.
#[derive(Default)]
struct Notices(Vec<Announce>);

impl WaylandIdle {
    fn new() -> Option<WaylandIdle> {
        let conn = Connection::connect_to_env().ok()?;
        let (globals, mut queue) = registry_queue_init::<Notices>(&conn).ok()?;
        let qh: QueueHandle<Notices> = queue.handle();
        // La version 2 seule a la notification qui ignore les inhibitions.
        let notifier: ext_idle_notifier_v1::ExtIdleNotifierV1 =
            globals.bind(&qh, 2..=2, ()).ok()?;
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ()).ok()?;
        let notification = notifier.get_input_idle_notification(NOTIFY_TIMEOUT_MS, &seat, &qh, ());
        let mut notices = Notices::default();
        queue.roundtrip(&mut notices).ok()?;
        Some(WaylandIdle {
            conn,
            queue,
            notices,
            notice: IdleNotice::new(NOTIFY_TIMEOUT_MS),
            _notification: notification,
        })
    }

    fn last_input(&mut self, now: Timestamp) -> Option<Timestamp> {
        let would_block = |error: &WaylandError| matches!(error, WaylandError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock);
        if let Err(error) = self.conn.flush()
            && !would_block(&error)
        {
            return None;
        }
        if let Some(guard) = self.queue.prepare_read()
            && let Err(error) = guard.read()
            && !would_block(&error)
        {
            return None;
        }
        self.queue.dispatch_pending(&mut self.notices).ok()?;
        for announce in self.notices.0.drain(..) {
            match announce {
                Announce::Idled => self.notice.idled(now),
                Announce::Resumed => self.notice.resumed(),
            }
        }
        Some(self.notice.last_input(now))
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Notices {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Notices: ignore wl_seat::WlSeat);
delegate_noop!(Notices: ext_idle_notifier_v1::ExtIdleNotifierV1);

impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for Notices {
    fn event(
        notices: &mut Self,
        _: &ext_idle_notification_v1::ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => notices.0.push(Announce::Idled),
            ext_idle_notification_v1::Event::Resumed => notices.0.push(Announce::Resumed),
            _ => {}
        }
    }
}
