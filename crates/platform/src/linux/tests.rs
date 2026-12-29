//! Tests sur de vrais serveurs, privés au test : un Xvfb et un bus D-Bus,
//! jamais ceux de la session de la personne qui lance les tests. Sans
//! `Xvfb` ni `dbus-daemon`, un test passe son tour, sauf en CI où il
//! échoue.

use std::io::BufRead;
use std::process::{Child, Command, Stdio};

use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

use super::*;

/// Lance `program` et lit la première ligne qu'il écrit (son adresse).
fn start(program: &str, args: &[&str]) -> Option<(Child, String)> {
    let spawned = crate::test_forks::spawn(
        Command::new(program)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    );
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) if std::env::var_os("CI").is_some() => panic!("{program} : {error}"),
        Err(_) => return None,
    };
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.take()?)
        .read_line(&mut line)
        .ok()?;
    Some((child, line.trim().to_owned()))
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Un serveur X virtuel, sans gestionnaire de fenêtres.
struct PrivateX {
    _server: Server,
    display: String,
}

impl PrivateX {
    fn start() -> Option<PrivateX> {
        let (child, number) = start(
            "Xvfb",
            &[
                "-displayfd",
                "1",
                "-nolisten",
                "tcp",
                "-screen",
                "0",
                "640x480x24",
            ],
        )?;
        Some(PrivateX {
            _server: Server(child),
            display: format!(":{number}"),
        })
    }

    fn link(&self) -> X11Link {
        X11Link::new(Some(self.display.clone()))
    }

    /// Sous Wayland, ce serveur joue XWayland.
    fn foreground(&self, session: Session) -> LinuxForeground {
        LinuxForeground {
            session,
            x11: self.link(),
            xwayland_running: || true,
        }
    }
}

/// Un bus D-Bus privé.
struct PrivateBus {
    _daemon: Server,
    address: String,
}

impl PrivateBus {
    fn start() -> Option<PrivateBus> {
        let (child, address) = start(
            "dbus-daemon",
            &["--session", "--nofork", "--print-address=1"],
        )?;
        Some(PrivateBus {
            _daemon: Server(child),
            address,
        })
    }

    fn connect(&self) -> zbus::Connection {
        dbus::build(zbus::conn::Builder::address(self.address.as_str())).unwrap()
    }

    /// Une connexion qui possède `name` et sert `iface` à `path`.
    fn serve<I: zbus::object_server::Interface>(
        &self,
        name: &'static str,
        path: &'static str,
        iface: I,
    ) -> zbus::Connection {
        dbus::build(
            zbus::conn::Builder::address(self.address.as_str())
                .name(name)
                .serve_at(path, iface),
        )
        .unwrap()
    }
}

/// Sans gestionnaire de fenêtres, rien n'est actif ; puis un gestionnaire
/// simulé désigne une fenêtre de ce processus, en plein écran.
#[test]
fn active_window_of_a_process() {
    let Some(server) = PrivateX::start() else {
        return;
    };
    let mut foreground = server.foreground(Session::X11);
    let pid = std::process::id();
    assert_eq!(foreground.current(), Foreground::Other);
    assert_eq!(foreground.is_fullscreen(pid), Some(false));

    let mut link = server.link();
    let x11 = link.connected().expect("serveur X");
    let window = x11.conn.generate_id().unwrap();
    x11.conn
        .create_window(
            0,
            window,
            x11.root,
            0,
            0,
            10,
            10,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .unwrap();
    let set = |target, name, kind: AtomEnum, values: &[u32]| {
        x11.conn
            .change_property32(PropMode::REPLACE, target, name, kind, values)
            .unwrap();
    };
    // Un client dans son propre espace de noms (Flatpak) écrit un pid qui
    // n'existe pas sur l'hôte : le serveur X donne le vrai.
    set(window, x11.atoms._NET_WM_PID, AtomEnum::CARDINAL, &[2]);
    set(
        window,
        x11.atoms._NET_WM_STATE,
        AtomEnum::ATOM,
        &[x11.atoms._NET_WM_STATE_FULLSCREEN],
    );
    set(
        x11.root,
        x11.atoms._NET_ACTIVE_WINDOW,
        AtomEnum::WINDOW,
        &[window],
    );
    x11.conn.sync().unwrap();

    assert_eq!(foreground.current(), Foreground::Process(pid));
    assert_eq!(foreground.is_fullscreen(pid), Some(true));
    assert_eq!(foreground.is_fullscreen(pid + 1), Some(false));

    // La racine désigne une fenêtre détruite : rien au premier plan.
    x11.conn.destroy_window(window).unwrap();
    x11.conn.sync().unwrap();
    assert_eq!(foreground.current(), Foreground::Other);

    assert_unknown_after_loss(server, foreground);
}

/// Sous Wayland, XWayland désigne ses fenêtres ; quand aucune n'a le
/// focus, ses clients ne sont pas au premier plan, et les autres programmes,
/// on ne sait pas (research.md R5).
#[test]
fn xwayland_window_under_wayland() {
    let Some(server) = PrivateX::start() else {
        return;
    };
    let mut foreground = server.foreground(Session::Wayland);
    let pid = std::process::id();

    let mut link = server.link();
    let x11 = link.connected().expect("serveur X");
    let set_active = |window| {
        x11.conn
            .change_property32(
                PropMode::REPLACE,
                x11.root,
                x11.atoms._NET_ACTIVE_WINDOW,
                AtomEnum::WINDOW,
                &[window],
            )
            .unwrap();
        x11.conn.sync().unwrap();
    };
    // Sans gestionnaire qui publie la fenêtre active, aucun client n'est sûr
    // d'être en arrière-plan.
    assert_eq!(
        foreground.current(),
        Foreground::NativeWayland {
            xwayland_clients: Vec::new()
        }
    );

    // Mutter : une fenêtre Wayland native a le focus.
    set_active(0);
    let Foreground::NativeWayland { xwayland_clients } = foreground.current() else {
        panic!("aucune fenêtre XWayland active");
    };
    assert!(xwayland_clients.contains(&pid));
    assert_eq!(foreground.is_fullscreen(pid), Some(false));

    let window = x11.conn.generate_id().unwrap();
    x11.conn
        .create_window(
            0,
            window,
            x11.root,
            0,
            0,
            10,
            10,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .unwrap();
    set_active(window);
    assert_eq!(foreground.current(), Foreground::Process(pid));

    // XWayland perdu.
    assert_unknown_after_loss(server, foreground);
}

/// Arrête le serveur : premier plan et plein écran deviennent inconnus.
/// Chaque observateur, connecté avant l'arrêt, ne sonde qu'une fois : une
/// seconde sonde rouvrirait la connexion, vers le serveur qui reprend le plus
/// souvent ce numéro d'écran, comme `_next` ici (#229).
fn assert_unknown_after_loss(server: PrivateX, mut foreground: LinuxForeground) {
    let pid = std::process::id();
    let mut fullscreen = server.foreground(foreground.session);
    assert!(fullscreen.is_fullscreen(pid).is_some());
    drop(server);
    let _next = PrivateX::start();
    assert_eq!(foreground.current(), Foreground::Unknown);
    assert_eq!(fullscreen.is_fullscreen(pid), None);
}

/// Sous Wayland, tant que XWayland ne tourne pas, aucun client X, et
/// l'agent ne s'y connecte pas : GNOME le ferait démarrer.
#[test]
fn no_connection_before_xwayland_runs() {
    let Some(server) = PrivateX::start() else {
        return;
    };
    let mut foreground = LinuxForeground {
        xwayland_running: || false,
        ..server.foreground(Session::Wayland)
    };
    assert_eq!(
        foreground.current(),
        Foreground::NativeWayland {
            xwayland_clients: Vec::new()
        }
    );
    assert_eq!(foreground.is_fullscreen(1), Some(false));

    // De ce processus, seule la connexion de l'observateur est cliente.
    let me = std::process::id();
    let clients = server.link().client_pids().expect("X-Resource");
    assert_eq!(clients.iter().filter(|pid| **pid == me).count(), 1);
}

/// Sous X11, l'inactivité vient de MIT-SCREEN-SAVER, et suit les actions
/// (ici, la remise à zéro que les jeux SDL font toutes les 30 s).
#[test]
fn idle_time_from_the_x_server() {
    let Some(server) = PrivateX::start() else {
        return;
    };
    let now = SystemClock::new().now();
    let mut idle = idle::Idle::probe(Session::X11, now, server.link(), || {
        panic!("pas de D-Bus sous X11")
    });
    let before = idle.last_input(now).expect("MIT-SCREEN-SAVER");
    assert!(before <= now);

    std::thread::sleep(std::time::Duration::from_millis(50));
    let mut link = server.link();
    let x11 = link.connected().unwrap();
    x11.conn
        .force_screen_saver(x11rb::protocol::xproto::ScreenSaver::RESET)
        .unwrap();
    x11.conn.sync().unwrap();
    let now = SystemClock::new().now();
    let after = idle.last_input(now).unwrap();
    assert!(after > before);
}

struct FakeMutter;

#[zbus::interface(name = "org.gnome.Mutter.IdleMonitor")]
impl FakeMutter {
    fn get_idletime(&self) -> u64 {
        42_000
    }
}

struct FakeKde;

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl FakeKde {
    fn get_session_idle_time(&self) -> u32 {
        7_000
    }
}

/// Le portail des réglages de GNOME, avec l'heure sur 12 heures et les
/// animations coupées.
struct FakePortal;

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl FakePortal {
    fn read_one(&self, namespace: &str, key: &str) -> zbus::fdo::Result<zbus::OwnedVariant> {
        let value = match (namespace, key) {
            ("org.gnome.desktop.interface", "clock-format") => zbus::Variant::from("12h"),
            ("org.gnome.desktop.interface", "enable-animations") => false.into(),
            _ => return Err(zbus::fdo::Error::Failed("réglage inconnu".into())),
        };
        Ok(value.try_into().unwrap())
    }
}

/// Format de l'heure et animations lus dans les Paramètres de GNOME ; sans
/// portail, rien n'est lu.
#[test]
fn gnome_clock_format_and_animations() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    let regional = |connection| LinuxRegional {
        bus: OnceLock::from(connection),
    };
    let without = regional(Some(bus.connect()));
    assert_eq!(without.gnome_clock_format(), None);
    assert_eq!(without.gnome_animations_off(), None);

    let _portal = bus.serve(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        FakePortal,
    );
    let gnome = regional(Some(bus.connect()));
    assert_eq!(gnome.gnome_clock_format(), Some(HourCycle::H12));
    assert_eq!(gnome.gnome_animations_off(), Some(true));
}

/// Hors X11 et sans `ext-idle-notify-v1` : Mutter, puis KDE, puis rien.
#[test]
fn idle_time_from_gnome_then_kde() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    let now = Timestamp(1_000_000);
    let probe = || {
        idle::Idle::probe(Session::Unknown, now, X11Link::default(), || {
            Some(bus.connect())
        })
    };
    assert!(matches!(probe(), idle::Idle::None));

    let _kde = bus.serve("org.freedesktop.ScreenSaver", "/ScreenSaver", FakeKde);
    assert_eq!(probe().last_input(now), Some(Timestamp(993_000)));

    let _mutter = bus.serve(
        "org.gnome.Mutter.IdleMonitor",
        "/org/gnome/Mutter/IdleMonitor/Core",
        FakeMutter,
    );
    assert_eq!(probe().last_input(now), Some(Timestamp(958_000)));
}

#[test]
fn sleep_and_wake_from_logind() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    let logind = dbus::build(
        zbus::conn::Builder::address(bus.address.as_str()).name("org.freedesktop.login1"),
    )
    .unwrap();
    let mut power = LinuxPower::on(bus.connect()).expect("abonnement");
    let emit = |conn: &zbus::Connection, start: bool| {
        zbus::block_on(conn.emit_signal(
            None::<&str>,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            &(start,),
        ))
        .unwrap();
    };
    emit(&logind, true);
    emit(&logind, false);
    // Le même signal venu d'un autre que logind ne compte pas.
    emit(&bus.connect(), true);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut seen = Vec::new();
    while seen.len() < 2 && std::time::Instant::now() < deadline {
        seen.extend(power.drain());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    seen.extend(power.drain());
    assert_eq!(seen, [PowerEvent::Suspending, PowerEvent::Resumed]);
}

fn autostart_in(dir: &Path, exe: &str) -> LinuxAutostart {
    LinuxAutostart {
        path: dir
            .join("autostart")
            .join(desktop_file_name("Temps de Jeu")),
        entry: autostart_entry("Temps de Jeu", Path::new(exe), &["--agent"]),
    }
}

#[test]
fn autostart_follows_the_app_but_never_undoes_a_choice() {
    let dir = tempfile::tempdir().unwrap();
    let autostart = autostart_in(dir.path(), "/opt/tdj/temps-de-jeu");
    assert_eq!(autostart.state(), AutostartState::NotRegistered);
    autostart.register().unwrap();
    assert_eq!(autostart.state(), AutostartState::Enabled);

    // L'app a été déplacée : le fichier suit.
    let moved = autostart_in(dir.path(), "/home/a/Apps/temps-de-jeu");
    moved.register().unwrap();
    assert_eq!(std::fs::read_to_string(&moved.path).unwrap(), moved.entry);

    // Un délai ajouté par le bureau reste : seul `Exec` est l'affaire de l'app.
    let delayed = format!("{}X-GNOME-Autostart-Delay=10\n", moved.entry);
    std::fs::write(&moved.path, &delayed).unwrap();
    moved.register().unwrap();
    assert_eq!(std::fs::read_to_string(&moved.path).unwrap(), delayed);

    // Désactivé depuis les réglages de GNOME : plus jamais touché.
    let disabled = moved.entry.replace(
        "X-GNOME-Autostart-enabled=true",
        "X-GNOME-Autostart-enabled=false",
    );
    std::fs::write(&moved.path, &disabled).unwrap();
    autostart.register().unwrap();
    assert_eq!(autostart.state(), AutostartState::DisabledByUser);
    assert_eq!(std::fs::read_to_string(&moved.path).unwrap(), disabled);
}

#[test]
fn the_menu_entry_follows_the_appimage_but_stays_removed() {
    let dir = tempfile::tempdir().unwrap();
    let at = |image: &str| {
        MenuEntry::in_dir(dir.path(), "Temps de Jeu", "temps-de-jeu", Path::new(image))
    };
    let entry = at("/home/a/TempsDeJeu.AppImage");
    entry.settle(true, b"png").unwrap();
    let written = std::fs::read_to_string(&entry.path).unwrap();
    assert!(written.contains("\nExec=/home/a/TempsDeJeu.AppImage\n"));
    assert_eq!(std::fs::read(&entry.icon).unwrap(), b"png");

    // Un détail changé par l'éditeur de menus reste.
    let edited = written.replace("Name=Temps de Jeu", "Name=Mes jeux");
    std::fs::write(&entry.path, &edited).unwrap();
    entry.settle(false, b"png").unwrap();
    assert_eq!(std::fs::read_to_string(&entry.path).unwrap(), edited);

    let moved = at("/home/a/Apps/TempsDeJeu.AppImage");
    moved.settle(false, b"png").unwrap();
    assert_eq!(std::fs::read_to_string(&moved.path).unwrap(), moved.entry);

    std::fs::remove_file(&moved.path).unwrap();
    moved.settle(false, b"png").unwrap();
    assert!(!moved.path.exists());
}
