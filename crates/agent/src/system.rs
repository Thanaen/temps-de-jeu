//! Les sources du système sur lequel l'agent tourne (contracts/platform.md).
//!
//! Chaque OS rend ses sources et son démarrage automatique, que `Agent::start`
//! reçoit. Elles sont créées sur le fil principal et n'en sortent pas : sous Windows
//! et macOS, les sources de veille ne passent pas d'un fil à l'autre.

use tdj_core::clock::SystemClock;
use tdj_core::tracker::Probe;

/// Le démarrage automatique de la session, sauf quand le dossier de données
/// est remplacé (`TDJ_DATA_DIR` : tests, mesures) : cette base n'est pas
/// celle de l'utilisateur, et l'agent ne doit pas s'inscrire à sa place.
fn session_autostart<S>(make: impl FnOnce() -> Option<S>) -> Option<S> {
    let overridden = std::env::var_os(tdj_store::DATA_DIR_ENV).is_some_and(|d| !d.is_empty());
    if overridden { None } else { make() }
}

/// Nom de l'entrée de démarrage automatique, telle que l'OS l'affiche.
#[cfg(any(windows, target_os = "linux"))]
const AUTOSTART_NAME: &str = "Temps de Jeu";

#[cfg(target_os = "linux")]
mod os {
    use tdj_platform::linux::{
        LinuxActivity, LinuxAutostart, LinuxForeground, LinuxPower, LinuxProcesses,
    };
    use tdj_platform::spawn::AGENT_ARG;

    use super::*;

    pub type Sources = (
        Probe<SystemClock, LinuxProcesses, LinuxForeground, LinuxActivity, Option<LinuxPower>>,
        Option<LinuxAutostart>,
    );

    pub fn sources() -> Result<Sources, String> {
        let processes = LinuxProcesses::new().ok_or("processus du compte illisibles")?;
        let probe = Probe {
            clock: SystemClock::new(),
            processes,
            foreground: LinuxForeground::new(),
            activity: LinuxActivity::default(),
            power: LinuxPower::new(),
        };
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok((
            probe,
            session_autostart(|| LinuxAutostart::new(AUTOSTART_NAME, exe, &[AGENT_ARG])),
        ))
    }
}

#[cfg(windows)]
mod os {
    use tdj_platform::spawn::AGENT_ARG;
    use tdj_platform::windows::{
        WindowsActivity, WindowsAutostart, WindowsForeground, WindowsPower, WindowsProcesses,
    };

    use super::*;

    pub type Sources = (
        Probe<
            SystemClock,
            WindowsProcesses,
            WindowsForeground,
            WindowsActivity,
            Option<WindowsPower>,
        >,
        Option<WindowsAutostart>,
    );

    pub fn sources() -> Result<Sources, String> {
        let processes = WindowsProcesses::new().ok_or("processus du compte illisibles")?;
        let probe = Probe {
            clock: SystemClock::new(),
            processes,
            foreground: WindowsForeground,
            activity: WindowsActivity::default(),
            power: WindowsPower::new(),
        };
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok((
            probe,
            session_autostart(|| Some(WindowsAutostart::new(AUTOSTART_NAME, exe, &[AGENT_ARG]))),
        ))
    }
}

#[cfg(target_os = "macos")]
mod os {
    use tdj_platform::macos::{MacActivity, MacAutostart, MacForeground, MacPower, MacProcesses};

    use super::*;

    pub type Sources = (
        Probe<SystemClock, MacProcesses, MacForeground, MacActivity, MacPower>,
        Option<MacAutostart>,
    );

    /// Le `.plist` livré dans le paquet de l'app lance `--agent`.
    const PLIST: &str = "temps-de-jeu.agent.plist";

    pub fn sources() -> Result<Sources, String> {
        let processes = MacProcesses::new().ok_or("processus du compte illisibles")?;
        let probe = Probe {
            clock: SystemClock::new(),
            processes,
            foreground: MacForeground,
            activity: MacActivity::default(),
            power: MacPower::new(),
        };
        Ok((probe, session_autostart(|| Some(MacAutostart::new(PLIST)))))
    }
}

pub use os::sources;
