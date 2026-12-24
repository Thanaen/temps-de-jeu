//! Les sources du système sur lequel l'agent tourne (contracts/platform.md).
//!
//! Chaque OS rend ses sources et son démarrage automatique, que `Agent::start`
//! reçoit. Elles sont créées sur le fil principal et n'en sortent pas : sous Windows
//! et macOS, les sources de veille ne passent pas d'un fil à l'autre.
//!
//! Quand le dossier de données est remplacé (`TDJ_DATA_DIR` : tests,
//! mesures), la base n'est pas celle de l'utilisateur : l'agent ne s'inscrit
//! pas à son démarrage automatique à sa place.

use tdj_core::clock::SystemClock;
use tdj_core::tracker::Probe;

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

    pub type SystemAgent = crate::Agent<
        SystemClock,
        LinuxProcesses,
        LinuxForeground,
        LinuxActivity,
        Option<LinuxPower>,
        Option<LinuxAutostart>,
    >;

    pub fn sources() -> Result<Sources, String> {
        let processes = LinuxProcesses::new().ok_or("processus du compte illisibles")?;
        let probe = Probe {
            clock: SystemClock::new(),
            processes,
            foreground: LinuxForeground::new(),
            activity: LinuxActivity::default(),
            power: LinuxPower::new(),
        };
        let exe = tdj_platform::spawn::app_executable().map_err(|e| e.to_string())?;
        Ok((
            probe,
            if tdj_store::data_dir_overridden() {
                None
            } else {
                LinuxAutostart::new(AUTOSTART_NAME, exe, &[AGENT_ARG])
            },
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

    pub type SystemAgent = crate::Agent<
        SystemClock,
        WindowsProcesses,
        WindowsForeground,
        WindowsActivity,
        Option<WindowsPower>,
        Option<WindowsAutostart>,
    >;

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
            (!tdj_store::data_dir_overridden())
                .then(|| WindowsAutostart::new(AUTOSTART_NAME, exe, &[AGENT_ARG])),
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

    pub type SystemAgent = crate::Agent<
        SystemClock,
        MacProcesses,
        MacForeground,
        MacActivity,
        MacPower,
        Option<MacAutostart>,
    >;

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
        Ok((
            probe,
            (!tdj_store::data_dir_overridden()).then(|| MacAutostart::new(PLIST)),
        ))
    }
}

/// À la désinstallation : l'app ne se lance plus à l'ouverture de session.
/// Réinstallée, elle s'inscrira de nouveau, sauf si la personne l'avait
/// désactivée (FR-016).
#[cfg(windows)]
pub fn forget_autostart() {
    use tdj_core::platform::AutostartState;

    if tdj_store::data_dir_overridden() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let autostart = tdj_platform::windows::WindowsAutostart::new(
        AUTOSTART_NAME,
        exe,
        &[tdj_platform::spawn::AGENT_ARG],
    );
    if autostart.unregister().ok() == Some(AutostartState::Enabled)
        && let Ok(database) = tdj_store::database_path()
        && database.exists()
        && let Ok(store) = tdj_store::Store::open(&database)
    {
        crate::run::forget_autostart(&store);
    }
}

/// L'AppImage s'ajoute au menu des applications à son premier lancement.
#[cfg(target_os = "linux")]
pub fn settle_menu_entry(store: &tdj_store::Store) {
    const KEY: &str = "menu_entry_added_at";
    /// `app_id` des fenêtres (crates/ui/src/lib.rs).
    const APP_ID: &str = "temps-de-jeu";
    const ICON: &[u8] =
        include_bytes!("../../../assets/icons/linux/hicolor/256x256/apps/temps-de-jeu.png");

    if tdj_store::data_dir_overridden() {
        return;
    }
    let Some(entry) = tdj_platform::linux::MenuEntry::of_this_appimage(AUTOSTART_NAME, APP_ID)
    else {
        return;
    };
    let settled = store
        .app_state(KEY)
        .map_err(|e| e.to_string())
        .and_then(|added| {
            entry
                .settle(added.is_none(), ICON)
                .map_err(|e| e.to_string())?;
            if added.is_none() {
                let now = jiff::Timestamp::now().as_millisecond().to_string();
                store.set_app_state(KEY, &now).map_err(|e| e.to_string())?;
            }
            Ok(())
        });
    if let Err(e) = settled {
        crate::report(format!("menu des applications : {e}"));
    }
}

pub use os::{SystemAgent, sources};
