//! Processus du compte courant sous macOS (research.md R4) : `sysinfo`, en
//! ne demandant que l'exécutable, le parent, l'utilisateur et l'heure de
//! création, ce qu'affiche un gestionnaire de tâches (FR-041). Windows a sa
//! propre source (`windows::WindowsProcesses`) : `sysinfo` y lit la mémoire
//! des processus. Linux aussi (`linux::LinuxProcesses`) : elle ne relit pas
//! à chaque sondage les processus déjà vus (docs/perf/boucle-de-suivi.md).

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, Uid, UpdateKind};
use tdj_core::clock::Timestamp;
use tdj_core::platform::{ProcessInfo, ProcessSource};

/// Les processus de l'utilisateur qui fait tourner l'agent (FR-055).
pub struct SystemProcesses {
    system: System,
    user: Uid,
}

impl SystemProcesses {
    /// `None` si le compte de l'agent ne peut pas être lu.
    pub fn new() -> Option<SystemProcesses> {
        let mut system = System::new().ok()?;
        let own = sysinfo::get_current_pid().ok()?;
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&[own]), true, refresh_kind());
        let user = system.process(own)?.user_id()?.clone();
        Some(SystemProcesses { system, user })
    }
}

/// L'exécutable et l'utilisateur ne changent pas pendant la vie d'un
/// processus : lus une fois. Ni mémoire, ni processeur, ni ligne de
/// commande, ni threads (que Linux liste comme des processus).
fn refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_user(UpdateKind::OnlyIfNotSet)
        .without_tasks()
}

impl ProcessSource for SystemProcesses {
    fn snapshot(&mut self) -> Vec<ProcessInfo> {
        self.system
            .refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
        self.system
            .processes()
            .values()
            .filter(|process| process.user_id() == Some(&self.user))
            .filter_map(|process| {
                let exe = process.exe().filter(|exe| !exe.as_os_str().is_empty())?;
                Some(ProcessInfo {
                    pid: process.pid().as_u32(),
                    parent_pid: process.parent().map(|pid| pid.as_u32()),
                    exe_path: exe.to_owned(),
                    started_at: started_at(process.start_time()),
                    steam_app_id: None,
                    runs_under_wine: false,
                })
            })
            .collect()
    }
}

/// `sysinfo` donne des secondes depuis l'époque Unix, 0 quand il ne sait pas.
fn started_at(seconds: u64) -> Option<Timestamp> {
    let millis = i64::try_from(seconds).ok()?.checked_mul(1000)?;
    (seconds > 0).then_some(Timestamp(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_sees_itself_once_and_not_its_threads() {
        // Des threads qui vivent pendant la lecture.
        let (stop, wait) = std::sync::mpsc::channel::<()>();
        let wait = std::sync::Arc::new(std::sync::Mutex::new(wait));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let wait = wait.clone();
                std::thread::spawn(move || {
                    let _ = wait.lock().unwrap().recv();
                })
            })
            .collect();
        let mut source = SystemProcesses::new().expect("sysinfo");
        let processes = source.snapshot();
        drop(stop);
        threads.into_iter().for_each(|t| t.join().unwrap());

        let own = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let same_exe = processes
            .iter()
            .filter(|p| std::fs::canonicalize(&p.exe_path).ok() == std::fs::canonicalize(&exe).ok())
            .filter(|p| p.parent_pid == Some(own))
            .count();
        assert_eq!(same_exe, 0, "des threads passent pour des processus");
        let me = processes
            .iter()
            .find(|p| p.pid == own)
            .expect("le processus du test est dans la liste");
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            std::fs::canonicalize(&me.exe_path).unwrap(),
            std::fs::canonicalize(exe).unwrap()
        );
        assert!(me.started_at.is_some());
        assert!(me.parent_pid.is_some());
    }

    #[test]
    fn unknown_start_time() {
        assert_eq!(started_at(0), None);
        assert_eq!(
            started_at(1_700_000_000),
            Some(Timestamp(1_700_000_000_000))
        );
        assert_eq!(started_at(u64::MAX), None);
    }
}
