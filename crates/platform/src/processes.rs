//! Processus du compte courant (research.md R4), commun aux trois OS :
//! `sysinfo`, en ne demandant que l'exécutable, le parent, l'utilisateur et
//! l'heure de création, ce qu'affiche un gestionnaire de tâches (FR-041).

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, Uid, UpdateKind};
use tdj_core::clock::Timestamp;
use tdj_core::platform::{ProcessInfo, ProcessSource};

/// Les processus de l'utilisateur qui fait tourner l'agent (FR-055).
pub struct SystemProcesses {
    system: System,
    /// `None` quand le système ne dit pas à qui appartient l'agent : alors
    /// aucun processus n'est rendu, plutôt que ceux de tout le monde.
    user: Option<Uid>,
}

impl SystemProcesses {
    pub fn new() -> Option<SystemProcesses> {
        let mut system = System::new().ok()?;
        let own = sysinfo::get_current_pid().ok()?;
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&[own]), true, refresh_kind());
        let user = system.process(own).and_then(|p| p.user_id()).cloned();
        Some(SystemProcesses { system, user })
    }
}

/// L'exécutable et l'utilisateur ne changent pas pendant la vie d'un
/// processus : lus une fois. Ni mémoire, ni processeur, ni ligne de commande.
fn refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_user(UpdateKind::OnlyIfNotSet)
}

impl ProcessSource for SystemProcesses {
    fn snapshot(&mut self) -> Vec<ProcessInfo> {
        let Some(user) = &self.user else {
            return Vec::new();
        };
        self.system
            .refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
        self.system
            .processes()
            .values()
            .filter(|process| process.user_id() == Some(user))
            .filter_map(|process| {
                Some(ProcessInfo {
                    pid: process.pid().as_u32(),
                    parent_pid: process.parent().map(|pid| pid.as_u32()),
                    exe_path: process.exe()?.to_owned(),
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
    fn the_agent_sees_itself_and_its_executable() {
        let mut source = SystemProcesses::new().expect("sysinfo");
        let processes = source.snapshot();
        let own = std::process::id();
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
