//! Adaptateurs Windows des traits de `tdj_core::platform` (T030, research.md
//! R5, R6, R9, R10). Les processus viennent de [`crate::processes`], commun
//! aux trois OS.
//!
//! Chaque bloc `unsafe` appelle une seule fonction Win32 avec des structures
//! locales initialisées et leur taille déclarée ; aucun pointeur ne survit à
//! l'appel, sauf celui de l'abonnement à la veille (voir [`WindowsPower`]).
#![allow(unsafe_code)]

pub(crate) mod rules;

use std::ffi::c_void;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use tdj_core::clock::{Clock, SystemClock, Timestamp};
use tdj_core::platform::{
    ActivitySource, Autostart, AutostartState, Foreground, ForegroundSource, LastInput, PowerEvent,
    PowerEvents, Regional, RegionalSettings,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, GetUserDefaultLocaleName, LOCALE_IFIRSTDAYOFWEEK,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification,
    PowerUnregisterSuspendResumeNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
};
use winreg::HKCU;

use rules::{Gamepads, covers, first_weekday, idle_millis, run_command, startup_approved};

/// Fenêtre au premier plan, lue à chaque tick : un appel système, sans
/// thread ni boucle de messages (research.md R5).
#[derive(Debug, Default)]
pub struct WindowsForeground;

fn foreground_window() -> Option<HWND> {
    // SAFETY : sans argument ; rend une fenêtre ou NULL.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_null()).then_some(window)
}

fn window_pid(window: HWND) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY : `pid` est une variable locale valide pendant l'appel.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    (pid != 0).then_some(pid)
}

impl ForegroundSource for WindowsForeground {
    fn current(&mut self) -> Foreground {
        match foreground_window().and_then(window_pid) {
            Some(pid) => Foreground::Process(pid),
            None => Foreground::Other,
        }
    }

    /// Géométrie seulement : la fenêtre au premier plan de `pid` couvre-t-elle
    /// son écran ?
    fn is_fullscreen(&mut self, pid: u32) -> Option<bool> {
        let Some(window) = foreground_window().filter(|w| window_pid(*w) == Some(pid)) else {
            return Some(false);
        };
        let mut rect = RECT::default();
        // SAFETY : `rect` est local ; la fenêtre peut avoir disparu, l'appel
        // échoue alors proprement.
        if unsafe { GetWindowRect(window, &mut rect) } == 0 {
            return None;
        }
        // SAFETY : sans pointeur ; rend toujours un écran avec ce drapeau.
        let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY : `info` est local et sa taille est déclarée.
        if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        let m = info.rcMonitor;
        Some(covers(
            (rect.left, rect.top, rect.right, rect.bottom),
            (m.left, m.top, m.right, m.bottom),
        ))
    }
}

/// Dernière action au clavier ou à la souris (`GetLastInputInfo`), et aux
/// manettes XInput pendant qu'un jeu tourne (research.md R6).
#[derive(Debug, Default)]
pub struct WindowsActivity {
    clock: SystemClock,
    /// Écoute des manettes, ouverte seulement pendant qu'un jeu tourne.
    gamepads: Option<Gamepads>,
    last_gamepad: Option<Timestamp>,
}

/// Numéro d'état de chaque manette XInput branchée.
fn gamepad_packets() -> [Option<u32>; 4] {
    std::array::from_fn(|slot| {
        let mut state = XINPUT_STATE::default();
        // SAFETY : `state` est local ; 0 = ERROR_SUCCESS.
        (unsafe { XInputGetState(slot as u32, &mut state) } == 0).then_some(state.dwPacketNumber)
    })
}

impl ActivitySource for WindowsActivity {
    fn last_input(&mut self) -> LastInput {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY : `info` est local et sa taille est déclarée.
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return LastInput::Unavailable;
        }
        // SAFETY : sans argument.
        let idle = idle_millis(unsafe { GetTickCount() }, info.dwTime);
        let now = self.clock.now();
        if let Some(pads) = &mut self.gamepads
            && pads.observe(gamepad_packets())
        {
            self.last_gamepad = Some(now);
        }
        let keyboard = Timestamp(now.0 - i64::from(idle));
        LastInput::At(self.last_gamepad.map_or(keyboard, |pad| pad.max(keyboard)))
    }

    fn set_gamepads_enabled(&mut self, enabled: bool) {
        match (enabled, self.gamepads.is_some()) {
            (true, false) => self.gamepads = Some(Gamepads::default()),
            (false, true) => self.gamepads = None,
            _ => {}
        }
    }
}

/// Événements de veille reçus par le rappel du système, en attente d'être
/// lus. Un seul abonnement par processus : celui de l'agent.
static POWER_EVENTS: Mutex<Vec<PowerEvent>> = Mutex::new(Vec::new());

unsafe extern "system" fn on_power(
    _context: *const c_void,
    kind: u32,
    _setting: *const c_void,
) -> u32 {
    let event = match kind {
        PBT_APMSUSPEND => PowerEvent::Suspending,
        // Envoyé à chaque réveil, que quelqu'un soit là ou non.
        PBT_APMRESUMEAUTOMATIC => PowerEvent::Resumed,
        _ => return 0,
    };
    POWER_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(event);
    0
}

/// Mise en veille et réveil (`PowerRegisterSuspendResumeNotification`,
/// research.md R9), sans fenêtre.
#[derive(Debug)]
pub struct WindowsPower {
    registration: isize,
}

impl WindowsPower {
    /// `None` si le système refuse l'abonnement : le cœur détecte alors la
    /// veille par les sauts d'horloge seuls.
    pub fn new() -> Option<WindowsPower> {
        // Le système garde l'adresse des paramètres jusqu'au désabonnement :
        // ils vivent jusqu'à la fin du processus (une seule fois, 16 octets).
        let params: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS =
            Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(on_power),
                Context: std::ptr::null_mut(),
            }));
        let mut registration: *mut c_void = std::ptr::null_mut();
        // SAFETY : `params` vit jusqu'à la fin du processus ; `registration`
        // est local. 0 = ERROR_SUCCESS.
        let status = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                (params as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast(),
                &mut registration,
            )
        };
        (status == 0).then_some(WindowsPower {
            registration: registration as isize,
        })
    }
}

impl Drop for WindowsPower {
    fn drop(&mut self) {
        // SAFETY : l'abonnement vient de `new` et n'est rendu qu'une fois.
        unsafe { PowerUnregisterSuspendResumeNotification(self.registration) };
    }
}

impl PowerEvents for WindowsPower {
    fn drain(&mut self) -> Vec<PowerEvent> {
        std::mem::take(
            &mut *POWER_EVENTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Démarrage à l'ouverture de session : valeur de `HKCU\…\Run` (FR-001). Une
/// désactivation depuis le Gestionnaire des tâches ou les Paramètres se lit
/// dans `StartupApproved\Run` ; l'app ne la défait jamais (FR-016).
#[derive(Debug, Clone)]
pub struct WindowsAutostart {
    name: String,
    exe: PathBuf,
}

impl WindowsAutostart {
    /// L'agent, lancé depuis l'exécutable de l'app, sous le nom « Temps de Jeu ».
    pub fn new(exe: PathBuf) -> WindowsAutostart {
        WindowsAutostart::named("Temps de Jeu", exe)
    }

    /// Sous un autre nom d'entrée (tests).
    pub fn named(name: &str, exe: PathBuf) -> WindowsAutostart {
        WindowsAutostart {
            name: name.to_owned(),
            exe,
        }
    }
}

impl Autostart for WindowsAutostart {
    /// N'écrit que `Run` : si l'utilisateur a désactivé l'entrée, elle le reste.
    fn register(&self) -> io::Result<()> {
        let (run, _) = HKCU.create_subkey(RUN_KEY)?;
        run.set_value(&self.name, &run_command(&self.exe))
    }

    fn state(&self) -> AutostartState {
        let registered = HKCU
            .open_subkey(RUN_KEY)
            .and_then(|run| run.get_value::<String, _>(&self.name))
            .is_ok();
        if !registered {
            return AutostartState::NotRegistered;
        }
        let approval = HKCU
            .open_subkey(APPROVED_KEY)
            .and_then(|key| key.get_raw_value(&self.name))
            .ok();
        if startup_approved(approval.as_ref().map(|value| &*value.bytes)) {
            AutostartState::Enabled
        } else {
            AutostartState::DisabledByUser
        }
    }
}

/// Langue, premier jour de la semaine (FR-054) et animations réduites.
#[derive(Debug, Default)]
pub struct WindowsRegional;

impl Regional for WindowsRegional {
    fn current(&self) -> RegionalSettings {
        let mut name = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
        // SAFETY : le tampon est local et sa taille est déclarée.
        let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
        let language = match usize::try_from(len) {
            Ok(len) if len > 1 => String::from_utf16_lossy(&name[..len - 1]),
            _ => "en-US".to_owned(),
        };

        let mut day = [0u16; 4];
        // SAFETY : NULL = langue de l'utilisateur ; le tampon est local et
        // sa taille est déclarée.
        let len = unsafe {
            GetLocaleInfoEx(
                std::ptr::null(),
                LOCALE_IFIRSTDAYOFWEEK,
                day.as_mut_ptr(),
                day.len() as i32,
            )
        };
        let day = usize::try_from(len).map_or(String::new(), |len| {
            String::from_utf16_lossy(&day[..len.min(day.len())])
        });

        let mut animations = 1i32;
        // SAFETY : SPI_GETCLIENTAREAANIMATION écrit un BOOL dans `animations`.
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animations as *mut i32).cast(),
                0,
            )
        };
        RegionalSettings {
            language,
            first_weekday: first_weekday(&day),
            reduce_motion: read != 0 && animations == 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_and_activity_answer() {
        let mut foreground = WindowsForeground;
        if let Foreground::Process(pid) = foreground.current() {
            assert!(foreground.is_fullscreen(pid).is_some());
        }
        assert_eq!(foreground.is_fullscreen(0), Some(false));

        let mut activity = WindowsActivity::default();
        activity.set_gamepads_enabled(true);
        let before = SystemClock::new().now();
        match activity.last_input() {
            LastInput::At(at) => assert!(
                at <= SystemClock::new().now() && at.0 > 0,
                "{at:?} {before:?}"
            ),
            LastInput::Unavailable => panic!("GetLastInputInfo"),
        }
        activity.set_gamepads_enabled(false);
    }

    #[test]
    fn power_subscription() {
        let mut power = WindowsPower::new().expect("abonnement à la veille");
        assert!(power.drain().is_empty());
    }

    #[test]
    fn autostart_entry_and_its_disabling() {
        let name = format!("Temps de Jeu (test {})", std::process::id());
        let exe = std::env::current_exe().unwrap();
        let autostart = WindowsAutostart::named(&name, exe.clone());
        assert_eq!(autostart.state(), AutostartState::NotRegistered);

        autostart.register().unwrap();
        let (run, _) = HKCU.create_subkey(RUN_KEY).unwrap();
        assert_eq!(
            run.get_value::<String, _>(&name).unwrap(),
            run_command(&exe)
        );
        assert_eq!(autostart.state(), AutostartState::Enabled);

        // Ce qu'écrit le Gestionnaire des tâches quand on désactive l'entrée.
        let (approved, _) = HKCU.create_subkey(APPROVED_KEY).unwrap();
        let disabled = winreg::RegValue {
            bytes: vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0].into(),
            vtype: winreg::enums::RegType::REG_BINARY,
        };
        approved.set_raw_value(&name, &disabled).unwrap();
        assert_eq!(autostart.state(), AutostartState::DisabledByUser);
        // S'inscrire de nouveau ne la réactive pas (FR-016).
        autostart.register().unwrap();
        assert_eq!(autostart.state(), AutostartState::DisabledByUser);

        approved.delete_value(&name).unwrap();
        run.delete_value(&name).unwrap();
        assert_eq!(autostart.state(), AutostartState::NotRegistered);
    }

    #[test]
    fn regional_settings() {
        let settings = WindowsRegional.current();
        assert!(settings.language.contains('-'), "{}", settings.language);
    }
}
