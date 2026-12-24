//! Adaptateurs Linux des traits de `tdj_core::platform` (T034, research.md
//! R4, R5, R6, R9, R10). Les règles sans appel système sont dans
//! [`crate::linux_rules`].
//!
//! Le premier plan vient du serveur X : sous Wayland, celui de XWayland ne
//! connaît que ses propres fenêtres, et la mesure des autres programmes est
//! dégradée (FR-056). L'inactivité vient du serveur X, du compositeur
//! Wayland (`ext-idle-notify-v1`) ou du bureau par D-Bus (GNOME, KDE).
//!
//! `zbus::block_on` suppose que rien dans le programme n'active la
//! fonction `tokio` de `zbus` : tous ses appels partageraient alors un seul
//! runtime, que le fil de logind garderait pour lui.

mod dbus;
mod idle;
mod locale;
mod processes;
mod x11;

pub use processes::LinuxProcesses;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use futures_lite::StreamExt;
use tdj_core::clock::{Clock, SystemClock, Timestamp};
use tdj_core::platform::{
    ActivitySource, Autostart, AutostartState, DEFAULT_LANGUAGE, Foreground, ForegroundSource,
    HourCycle, LastInput, PowerEvent, PowerEvents, Regional, RegionalSettings,
};

use crate::gamepads::Gamepads;
use crate::linux_rules::{
    Session, autostart_entry, autostart_state, desktop_exec, desktop_file_name, is_gnome,
    kde_animations_off, language, menu_entry, session, xwayland_serves,
};
use x11::{Active, X11Link};

/// Type de la session graphique de l'agent.
fn current_session() -> Session {
    let var = |name| std::env::var(name).ok();
    session(
        var("XDG_SESSION_TYPE").as_deref(),
        var("WAYLAND_DISPLAY").as_deref(),
        var("DISPLAY").as_deref(),
    )
}

/// Fenêtre active selon le serveur X, lue à chaque sondage (deux
/// allers-retours, research.md R5). Sous Wayland, ce serveur est XWayland.
#[derive(Debug)]
pub struct LinuxForeground {
    session: Session,
    x11: X11Link,
    /// Sous Wayland, XWayland sert déjà `DISPLAY`. Sans cette vérification,
    /// la première connexion le ferait démarrer (GNOME le lance à la
    /// demande). Une fois ouverte, la connexion le garde en vie.
    xwayland_running: fn() -> bool,
}

impl Default for LinuxForeground {
    fn default() -> Self {
        LinuxForeground::new()
    }
}

impl LinuxForeground {
    /// Sans connexion : elle s'ouvre au premier sondage.
    pub fn new() -> LinuxForeground {
        LinuxForeground {
            session: current_session(),
            x11: X11Link::default(),
            xwayland_running,
        }
    }

    fn active(&mut self) -> Active {
        match self.session {
            Session::X11 => self.x11.active(),
            // Sans XWayland, aucune fenêtre X n'existe.
            Session::Wayland if !self.x11.is_open() && !(self.xwayland_running)() => {
                Active::Nothing
            }
            Session::Wayland => self.x11.active(),
            Session::Unknown => Active::Unknown,
        }
    }

    /// Clients de XWayland, aucun sans connexion.
    fn xwayland_clients(&mut self) -> Foreground {
        if !self.x11.is_open() {
            return Foreground::NativeWayland {
                xwayland_clients: Vec::new(),
            };
        }
        self.x11
            .client_pids()
            .map_or(Foreground::Unknown, |xwayland_clients| {
                Foreground::NativeWayland { xwayland_clients }
            })
    }
}

impl ForegroundSource for LinuxForeground {
    fn current(&mut self) -> Foreground {
        match (self.session, self.active()) {
            (_, Active::Window { pid, .. }) => Foreground::Process(pid),
            // XWayland ne connaît que ses fenêtres : quand aucune n'a le
            // focus, une fenêtre Wayland native l'a, ou aucune (vérifié sous
            // Mutter 46, research.md R5).
            (Session::Wayland, Active::Nothing) => self.xwayland_clients(),
            // Propriété absente : Mutter tant qu'aucune fenêtre X n'a eu le
            // focus, ou un gestionnaire qui ne la publie pas. Aucun client
            // n'est alors sûr d'être en arrière-plan ; un jeu reste dégradé
            // tant qu'il n'a pas été vu au premier plan.
            (Session::Wayland, Active::Unmanaged) => Foreground::NativeWayland {
                xwayland_clients: Vec::new(),
            },
            (_, Active::Nothing | Active::Unmanaged) => Foreground::Other,
            (_, Active::Unknown) => Foreground::Unknown,
        }
    }

    /// `_NET_WM_STATE_FULLSCREEN` sur la fenêtre active de ce processus.
    fn is_fullscreen(&mut self, pid: u32) -> Option<bool> {
        match self.active() {
            Active::Window { id, pid: active } if active == pid => self.x11.fullscreen(id),
            Active::Window { .. } | Active::Nothing | Active::Unmanaged => Some(false),
            Active::Unknown => None,
        }
    }
}

/// Un processus `Xwayland` de ce compte qui sert `DISPLAY` (`/proc`, sans
/// connexion). Celui de gamescope en sert un autre.
fn xwayland_running() -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let Some(display) = std::env::var("DISPLAY").ok() else {
        return false;
    };
    let Ok(me) = std::fs::metadata("/proc/self") else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.bytes().all(|b| b.is_ascii_digit()))
            && entry.metadata().is_ok_and(|meta| meta.uid() == me.uid())
            && std::fs::read(entry.path().join("cmdline"))
                .is_ok_and(|cmdline| xwayland_serves(&cmdline, &display))
    })
}

/// Dernière action au clavier ou à la souris (serveur X, compositeur
/// Wayland ou bureau, research.md R6), et aux manettes par `gilrs` pendant
/// qu'un jeu tourne.
#[derive(Debug, Default)]
pub struct LinuxActivity {
    clock: SystemClock,
    /// Cherchée au premier sondage. Une source muette (bureau pas encore
    /// prêt à l'ouverture de session, ou relancé) est cherchée de nouveau,
    /// au plus une fois par minute.
    idle: Option<idle::Idle>,
    probed_at: Option<Timestamp>,
    gamepads: Gamepads,
}

const PROBE_AGAIN_MS: i64 = 60_000;

impl LinuxActivity {
    fn keyboard(&mut self, now: Timestamp) -> Option<Timestamp> {
        if let Some(at) = self.idle.as_mut().and_then(|idle| idle.last_input(now)) {
            return Some(at);
        }
        let due = self
            .probed_at
            .is_none_or(|at| (now.0 - at.0).abs() >= PROBE_AGAIN_MS);
        if !due {
            return None;
        }
        self.probed_at = Some(now);
        let idle = self.idle.insert(idle::Idle::probe(
            current_session(),
            now,
            X11Link::default(),
            dbus::session_bus,
        ));
        idle.last_input(now)
    }
}

impl ActivitySource for LinuxActivity {
    fn last_input(&mut self) -> LastInput {
        let now = self.clock.now();
        let Some(keyboard) = self.keyboard(now) else {
            return LastInput::Unavailable;
        };
        let pad = self.gamepads.last_action(now);
        LastInput::At(pad.map_or(keyboard, |pad| pad.max(keyboard)))
    }

    fn set_gamepads_enabled(&mut self, enabled: bool) {
        self.gamepads.set_enabled(enabled);
    }
}

/// Mise en veille et réveil par le signal `PrepareForSleep` de logind
/// (research.md R9), reçu sur un fil qui attend sans sonder.
#[derive(Debug)]
pub struct LinuxPower {
    events: Arc<Mutex<Vec<PowerEvent>>>,
    conn: zbus::Connection,
}

impl LinuxPower {
    /// `None` sans logind (bus système absent) : le cœur détecte alors la
    /// veille par les sauts d'horloge seuls.
    pub fn new() -> Option<LinuxPower> {
        LinuxPower::on(dbus::system_bus()?)
    }

    fn on(conn: zbus::Connection) -> Option<LinuxPower> {
        // Le bus ne transmet que les signaux du détenteur du nom.
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.login1")
            .path("/org/freedesktop/login1")
            .interface("org.freedesktop.login1.Manager")
            .member("PrepareForSleep")
            .build()
            .ok()?;
        let mut stream =
            zbus::block_on(zbus::MessageStream::for_match_rule(rule, &conn, None)).ok()?;
        let events = Arc::new(Mutex::new(Vec::new()));
        let weak: Weak<Mutex<Vec<PowerEvent>>> = Arc::downgrade(&events);
        std::thread::Builder::new()
            .name("tdj-logind".into())
            .spawn(move || {
                zbus::block_on(async move {
                    // Le flux se termine quand `drop` ferme la connexion.
                    while let Some(Ok(message)) = stream.next().await {
                        let Ok(start) = message.body().deserialize::<bool>() else {
                            continue;
                        };
                        let Some(events) = weak.upgrade() else {
                            return;
                        };
                        events
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push(if start {
                                PowerEvent::Suspending
                            } else {
                                PowerEvent::Resumed
                            });
                    }
                });
            })
            .ok()?;
        Some(LinuxPower { events, conn })
    }
}

impl Drop for LinuxPower {
    fn drop(&mut self) {
        let _ = zbus::block_on(self.conn.clone().close());
    }
}

impl PowerEvents for LinuxPower {
    fn drain(&mut self) -> Vec<PowerEvent> {
        std::mem::take(
            &mut *self
                .events
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

/// Démarrage à l'ouverture de session (FR-001) : un fichier `.desktop` dans
/// `~/.config/autostart` (spécification XDG Autostart), qui lance
/// l'exécutable avec ses arguments (`--agent`).
#[derive(Debug, Clone)]
pub struct LinuxAutostart {
    path: PathBuf,
    entry: String,
}

impl LinuxAutostart {
    /// `None` sans dossier de configuration (`$HOME` inconnu).
    pub fn new(name: &str, exe: PathBuf, args: &[&str]) -> Option<LinuxAutostart> {
        let dir = dirs::config_dir()?.join("autostart");
        Some(LinuxAutostart {
            path: dir.join(desktop_file_name(name)),
            entry: autostart_entry(name, &exe, args),
        })
    }
}

/// Écrit `path` d'un coup, par un fichier temporaire : jamais à moitié.
/// `replace` faux : un fichier apparu entre-temps est gardé.
fn write_at_once(path: &Path, content: &[u8], replace: bool) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".tdj-{}", std::process::id()));
    let written = std::fs::File::create(&temp)
        .and_then(|mut file| file.write_all(content))
        .and_then(|()| {
            if replace {
                std::fs::rename(&temp, path)
            } else {
                match std::fs::hard_link(&temp, path) {
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
                    other => other,
                }
            }
        });
    let _ = std::fs::remove_file(&temp);
    written
}

/// L'AppImage dans le menu des applications (research.md R15) : un fichier
/// `.desktop` et son icône, dans le dossier de données de l'utilisateur.
/// Aucun installeur ne le fait à sa place.
#[derive(Debug, Clone)]
pub struct MenuEntry {
    path: PathBuf,
    entry: String,
    icon: PathBuf,
}

impl MenuEntry {
    /// `id` est l'`app_id` des fenêtres. `None` hors d'une AppImage, ou sans
    /// dossier personnel.
    pub fn of_this_appimage(name: &str, id: &str) -> Option<MenuEntry> {
        let image = crate::spawn::app_executable().ok()?;
        if std::env::current_exe().ok()? == image {
            return None;
        }
        Some(MenuEntry::in_dir(&dirs::data_dir()?, name, id, &image))
    }

    fn in_dir(data: &Path, name: &str, id: &str, image: &Path) -> MenuEntry {
        MenuEntry {
            path: data.join("applications").join(format!("{id}.desktop")),
            entry: menu_entry(name, id, image),
            icon: data.join(format!("icons/hicolor/256x256/apps/{id}.png")),
        }
    }

    /// Au premier lancement (`first`), ajoute l'entrée et son icône, un PNG
    /// de 256 px. Ensuite, réécrit seulement une entrée qui lance un autre
    /// fichier (AppImage déplacée) : retirée du menu, elle le reste.
    pub fn settle(&self, first: bool, icon: &[u8]) -> io::Result<()> {
        match std::fs::read_to_string(&self.path) {
            Ok(current) if desktop_exec(&current) == desktop_exec(&self.entry) => return Ok(()),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !first {
                    return Ok(());
                }
            }
            Err(error) => return Err(error),
        }
        write_at_once(&self.icon, icon, true)?;
        write_at_once(&self.path, self.entry.as_bytes(), true)
    }
}

impl Autostart for LinuxAutostart {
    /// Crée le fichier, ou le met à jour s'il est actif et ne lance plus
    /// le bon exécutable (app déplacée, mise à jour). Désactivé par la
    /// personne, il n'est jamais touché (FR-016).
    fn register(&self) -> io::Result<()> {
        match std::fs::read_to_string(&self.path) {
            Ok(current) => {
                if autostart_state(Some(&current)) == AutostartState::Enabled
                    && desktop_exec(&current) != desktop_exec(&self.entry)
                {
                    write_at_once(&self.path, self.entry.as_bytes(), true)
                } else {
                    Ok(())
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                write_at_once(&self.path, self.entry.as_bytes(), false)
            }
            Err(error) => Err(error),
        }
    }

    /// Fichier supprimé ou désactivé dans les réglages du bureau.
    fn state(&self) -> AutostartState {
        autostart_state(std::fs::read_to_string(&self.path).ok().as_deref())
    }
}

/// Langue (variables de locale), premier jour de la semaine (locale glibc,
/// FR-054) et mouvement réduit (réglage de GNOME par le portail XDG, ou
/// facteur d'animation de KDE).
#[derive(Debug, Default)]
pub struct LinuxRegional {
    bus: OnceLock<Option<zbus::Connection>>,
}

impl Regional for LinuxRegional {
    fn current(&self) -> RegionalSettings {
        let var = |name: &str| std::env::var(name).ok();
        let gnome = is_gnome(var("XDG_CURRENT_DESKTOP").as_deref());
        RegionalSettings {
            language: language(var).unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned()),
            first_weekday: locale::first_day(),
            hour_cycle: gnome
                .then(|| self.gnome_clock_format())
                .flatten()
                .or_else(locale::hours)
                .unwrap_or_default(),
            reduce_motion: gnome
                .then(|| self.gnome_animations_off())
                .flatten()
                .or_else(|| {
                    let kdeglobals = dirs::config_dir()?.join("kdeglobals");
                    kde_animations_off(&std::fs::read_to_string(kdeglobals).ok()?)
                })
                == Some(true),
        }
    }
}

impl LinuxRegional {
    /// `org.gnome.desktop.interface enable-animations`.
    fn gnome_animations_off(&self) -> Option<bool> {
        let value = self.gnome_setting("enable-animations")?;
        bool::try_from(value).ok().map(|animations| !animations)
    }

    /// `org.gnome.desktop.interface clock-format` (« Format de l'heure »
    /// dans les Paramètres de GNOME) : `12h` ou `24h`.
    fn gnome_clock_format(&self) -> Option<HourCycle> {
        let value = self.gnome_setting("clock-format")?;
        match String::try_from(value).ok()?.as_str() {
            "12h" => Some(HourCycle::H12),
            "24h" => Some(HourCycle::H24),
            _ => None,
        }
    }

    /// Un réglage de `org.gnome.desktop.interface`, par le portail des
    /// réglages.
    fn gnome_setting(&self, key: &str) -> Option<zbus::OwnedVariant> {
        let bus = self.bus.get_or_init(dbus::session_bus).as_ref()?;
        let reply = dbus::call(
            bus,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "ReadOne",
            &("org.gnome.desktop.interface", key),
        )?;
        reply.body().deserialize().ok()
    }
}

#[cfg(test)]
mod tests;
