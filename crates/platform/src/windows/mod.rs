//! Adaptateurs Windows des traits de `tdj_core::platform` (T030, research.md
//! R4, R5, R6, R9, R10). Les règles sans appel système sont dans
//! [`crate::windows_rules`].
//!
//! Chaque bloc `unsafe` appelle une fonction Win32 avec des structures
//! locales initialisées et leur taille déclarée ; aucun pointeur ne survit à
//! l'appel, sauf celui de l'abonnement à la veille (voir [`WindowsPower`]).
#![allow(unsafe_code)]

mod processes;
mod steam;

pub use processes::WindowsProcesses;
pub use steam::read_friends;

use std::ffi::c_void;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tdj_core::clock::{Clock, SystemClock, Timestamp};
use tdj_core::platform::{
    ActivitySource, Autostart, AutostartState, DEFAULT_LANGUAGE, Foreground, ForegroundSource,
    HourCycle, LastInput, PowerEvent, PowerEvents, Regional, RegionalSettings,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, GetUserPreferredUILanguages, LOCALE_IFIRSTDAYOFWEEK, LOCALE_RETURN_NUMBER,
    LOCALE_SSHORTTIME, MUI_LANGUAGE_NAME,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerRegisterSuspendResumeNotification,
    PowerUnregisterSuspendResumeNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, GWL_STYLE, GetForegroundWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsZoomed, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND,
    SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, SystemParametersInfoW,
    WS_CAPTION,
};
use winreg::HKCU;

use crate::windows_rules::{
    KeyboardInput, Rect, XInputPackets, covers, first_language, first_weekday, run_command,
    startup_approved,
};

/// Fenêtre au premier plan, lue à chaque tick : un appel système, sans
/// thread ni boucle de messages (research.md R5, note Windows).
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

fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

impl ForegroundSource for WindowsForeground {
    fn current(&mut self) -> Foreground {
        match foreground_window().and_then(window_pid) {
            Some(pid) => Foreground::Process(pid),
            None => Foreground::Other,
        }
    }

    /// Géométrie seulement : la fenêtre au premier plan de `pid` couvre-t-elle
    /// son écran sans être simplement agrandie ?
    fn is_fullscreen(&mut self, pid: u32) -> Option<bool> {
        let Some(window) = foreground_window().filter(|w| window_pid(*w) == Some(pid)) else {
            return Some(false);
        };
        // SAFETY : sans pointeur. Une fenêtre agrandie avec sa barre de titre
        // déborde de son écran sans être en plein écran ; un jeu sans bordure
        // agrandi, lui, n'a pas de barre de titre.
        let titled_and_zoomed = unsafe {
            IsZoomed(window) != 0
                && (GetWindowLongW(window, GWL_STYLE) as u32) & WS_CAPTION == WS_CAPTION
        };
        if titled_and_zoomed {
            return Some(false);
        }
        let mut window_rect = RECT::default();
        // SAFETY : `window_rect` est local ; si la fenêtre a disparu, l'appel
        // échoue proprement.
        if unsafe { GetWindowRect(window, &mut window_rect) } == 0 {
            return None;
        }
        // SAFETY : sans pointeur.
        let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY : `info` est local et sa taille est déclarée.
        if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        Some(covers(rect(window_rect), rect(info.rcMonitor)))
    }
}

/// Dernière action au clavier ou à la souris (`GetLastInputInfo`), et aux
/// manettes XInput pendant qu'un jeu tourne (research.md R6, note Windows).
#[derive(Debug, Default)]
pub struct WindowsActivity {
    clock: SystemClock,
    keyboard: KeyboardInput,
    /// Écoute des manettes, ouverte seulement pendant qu'un jeu tourne.
    gamepads: Option<XInputPackets>,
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
        let now_tick = unsafe { GetTickCount() };
        let now = self.clock.now();
        let keyboard = self.keyboard.at(info.dwTime, now_tick, now);
        if let Some(pads) = &mut self.gamepads
            && pads.observe(gamepad_packets())
        {
            self.last_gamepad = Some(now);
        }
        LastInput::At(self.last_gamepad.map_or(keyboard, |pad| pad.max(keyboard)))
    }

    fn set_gamepads_enabled(&mut self, enabled: bool) {
        if enabled != self.gamepads.is_some() {
            self.gamepads = enabled.then(|| XInputPackets::new(gamepad_packets()));
        }
    }
}

/// Un seul abonnement à la veille par processus : celui de l'agent.
static POWER_SUBSCRIBED: AtomicBool = AtomicBool::new(false);

/// Événements de veille reçus par le rappel du système, en attente d'être
/// lus.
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
    registration: HPOWERNOTIFY,
}

impl WindowsPower {
    /// `None` si le système refuse l'abonnement, ou s'il existe déjà : le
    /// cœur détecte alors la veille par les sauts d'horloge seuls.
    pub fn new() -> Option<WindowsPower> {
        if POWER_SUBSCRIBED.swap(true, Ordering::SeqCst) {
            return None;
        }
        // Le système garde l'adresse des paramètres jusqu'au désabonnement,
        // et un rappel peut encore courir juste après : ils vivent jusqu'à la
        // fin du processus (16 octets, une fois par abonnement).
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
        if status != 0 {
            POWER_SUBSCRIBED.store(false, Ordering::SeqCst);
            return None;
        }
        Some(WindowsPower {
            registration: registration as HPOWERNOTIFY,
        })
    }
}

impl Drop for WindowsPower {
    fn drop(&mut self) {
        // SAFETY : l'abonnement vient de `new` et n'est rendu qu'une fois.
        unsafe { PowerUnregisterSuspendResumeNotification(self.registration) };
        POWER_EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        POWER_SUBSCRIBED.store(false, Ordering::SeqCst);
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
    /// Nom de l'entrée, tel que le Gestionnaire des tâches l'affiche.
    name: String,
    command: String,
}

impl WindowsAutostart {
    pub fn new(name: &str, exe: PathBuf, args: &[&str]) -> WindowsAutostart {
        WindowsAutostart {
            name: name.to_owned(),
            command: run_command(&exe, args),
        }
    }

    /// Retire l'entrée si elle lance cet exécutable, pas une autre copie de
    /// l'app. Rend l'état d'avant. Le choix de la personne
    /// (`StartupApproved`) reste : réinstallée, l'app le retrouve (FR-016).
    pub fn unregister(&self) -> io::Result<AutostartState> {
        let run = HKCU.open_subkey_with_flags(
            RUN_KEY,
            winreg::enums::KEY_QUERY_VALUE | winreg::enums::KEY_SET_VALUE,
        )?;
        if run.get_value::<String, _>(&self.name).ok().as_ref() != Some(&self.command) {
            return Ok(AutostartState::NotRegistered);
        }
        let before = self.state();
        run.delete_value(&self.name)?;
        Ok(before)
    }
}

impl Autostart for WindowsAutostart {
    /// N'écrit que `Run` : si l'utilisateur a désactivé l'entrée, elle le reste.
    fn register(&self) -> io::Result<()> {
        let (run, _) = HKCU.create_subkey(RUN_KEY)?;
        run.set_value(&self.name, &self.command)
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

/// Langue d'affichage, premier jour de la semaine (FR-054) et animations
/// réduites.
#[derive(Debug, Default)]
pub struct WindowsRegional;

/// Langue d'affichage de Windows (FR-015), et non le format régional.
fn display_language() -> Option<String> {
    let mut count = 0u32;
    let mut buffer = [0u16; 256];
    let mut len = buffer.len() as u32;
    // SAFETY : le tampon est local et sa taille est déclarée.
    let ok = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut len)
    };
    if ok == 0 {
        return None;
    }
    first_language(&buffer[..(len as usize).min(buffer.len())])
}

/// Premier jour de la semaine du format régional de l'utilisateur.
fn first_day() -> u32 {
    let mut day = 0u32;
    // SAFETY : NULL = format de l'utilisateur ; avec LOCALE_RETURN_NUMBER,
    // le système écrit un nombre de 32 bits, soit deux caractères UTF-16.
    unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            LOCALE_IFIRSTDAYOFWEEK | LOCALE_RETURN_NUMBER,
            (&mut day as *mut u32).cast(),
            2,
        )
    };
    day
}

/// Cycle horaire de l'heure courte du format régional de l'utilisateur
/// (« HH:mm » ou « h:mm tt »).
fn hour_cycle() -> Option<HourCycle> {
    let mut buffer = [0u16; 80];
    // SAFETY : NULL = format de l'utilisateur ; le tampon est local et sa
    // taille, en caractères UTF-16, est déclarée.
    let len = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            LOCALE_SSHORTTIME,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    // `len` compte le zéro final ; 0 signale un échec.
    let pattern = String::from_utf16_lossy(buffer.get(..(len as usize).checked_sub(1)?)?);
    HourCycle::of_pattern(&pattern)
}

impl Regional for WindowsRegional {
    fn current(&self) -> RegionalSettings {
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
            language: display_language().unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned()),
            first_weekday: first_weekday(first_day()),
            hour_cycle: hour_cycle().unwrap_or_default(),
            reduce_motion: read != 0 && animations == 0,
        }
    }
}

/// Laisse le processus `pid` prendre le premier plan : l'agent l'a reçu du
/// clic sur l'icône, le popover qu'il lance en a besoin pour savoir quand il
/// le perd. Sans effet si l'agent ne l'a pas.
pub fn allow_foreground(pid: u32) {
    // SAFETY : sans pointeur, un identifiant de processus.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid) };
}

/// Laisse n'importe quel processus prendre le premier plan, jusqu'à la
/// prochaine saisie : une interface lancée alors que la fenêtre est ouverte
/// le passe ainsi à celle-ci, dont elle ignore le processus.
pub fn allow_any_foreground() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY : sans pointeur, une constante.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Agrandit la fenêtre `hwnd` de `extra` pixels physiques vers le haut : son
/// bord bas ne bouge pas. Le popover posé au-dessus de l'icône reste ainsi
/// collé à la barre des tâches quand il passe au panneau en jeu.
pub fn grow_upward(hwnd: isize, extra: i32) -> io::Result<()> {
    let hwnd = hwnd as HWND;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY : `hwnd` vient de la fenêtre en marche, `rect` est à nous.
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY : sans pointeur hors `hwnd` ; la fenêtre garde son rang.
    let moved = unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            rect.left,
            rect.top - extra,
            rect.right - rect.left,
            rect.bottom - rect.top + extra,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    if moved == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_answers() {
        let mut foreground = WindowsForeground;
        if let Foreground::Process(pid) = foreground.current() {
            assert!(foreground.is_fullscreen(pid).is_some());
        }
        assert_eq!(foreground.is_fullscreen(0), Some(false));
    }

    /// Sans toucher à rien, la dernière action ne bouge pas d'une lecture à
    /// l'autre.
    #[test]
    fn last_input_is_stable_without_input() {
        let mut activity = WindowsActivity::default();
        activity.set_gamepads_enabled(true);
        let first = activity.last_input();
        let LastInput::At(at) = first else {
            panic!("GetLastInputInfo : {first:?}");
        };
        assert!(at <= SystemClock::new().now());
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(activity.last_input(), first);
        activity.set_gamepads_enabled(false);
    }

    #[test]
    fn one_power_subscription_per_process() {
        let mut power = WindowsPower::new().expect("abonnement à la veille");
        assert!(WindowsPower::new().is_none());
        assert!(power.drain().is_empty());
        drop(power);
        assert!(WindowsPower::new().is_some());
    }

    /// Retire les valeurs de test du registre, même si le test échoue.
    struct Cleanup(String);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            for key in [RUN_KEY, APPROVED_KEY] {
                if let Ok(key) = HKCU.open_subkey_with_flags(key, winreg::enums::KEY_SET_VALUE) {
                    let _ = key.delete_value(&self.0);
                }
            }
        }
    }

    #[test]
    fn autostart_entry_and_its_disabling() {
        let name = format!("Temps de Jeu (test {})", std::process::id());
        let _cleanup = Cleanup(name.clone());
        let exe = PathBuf::from(r"C:\Temps de Jeu\temps-de-jeu.exe");
        let autostart = WindowsAutostart::new(&name, exe, &["--agent"]);
        assert_eq!(autostart.state(), AutostartState::NotRegistered);

        autostart.register().unwrap();
        let (run, _) = HKCU.create_subkey(RUN_KEY).unwrap();
        assert_eq!(
            run.get_value::<String, _>(&name).unwrap(),
            r#""C:\Temps de Jeu\temps-de-jeu.exe" --agent"#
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

        // La désinstallation d'une autre copie n'y touche pas ; celle-ci
        // retire l'entrée et garde le choix.
        let other = WindowsAutostart::new(&name, PathBuf::from(r"C:\Autre\tdj.exe"), &["--agent"]);
        assert_eq!(other.unregister().unwrap(), AutostartState::NotRegistered);
        assert_eq!(autostart.state(), AutostartState::DisabledByUser);
        assert_eq!(
            autostart.unregister().unwrap(),
            AutostartState::DisabledByUser
        );
        assert_eq!(autostart.state(), AutostartState::NotRegistered);
        autostart.register().unwrap();
        assert_eq!(autostart.state(), AutostartState::DisabledByUser);
    }

    #[test]
    fn regional_settings() {
        let settings = WindowsRegional.current();
        assert!(settings.language.contains('-'), "{}", settings.language);
    }
}
