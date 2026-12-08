//! Processus du compte sous Windows (research.md R4), par les API natives.
//!
//! `sysinfo` ouvre chaque processus avec le droit de lire sa mémoire et lit
//! le chemin de l'exécutable dans celle-ci : un anti-triche peut le
//! remarquer, et un jeu lancé en administrateur ou protégé n'a alors pas de
//! chemin. Ici, chaque processus n'est ouvert qu'avec
//! `PROCESS_QUERY_LIMITED_INFORMATION`, le droit d'un gestionnaire de tâches
//! (FR-041) : chemin, heure de création et compte, rien d'autre.

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use tdj_core::platform::{ProcessInfo, ProcessSource};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use crate::windows_rules::filetime_to_timestamp;

/// Un handle fermé à la fin de sa portée.
struct Handle(HANDLE);

impl Handle {
    fn new(raw: HANDLE) -> Option<Handle> {
        (!raw.is_null() && raw != INVALID_HANDLE_VALUE).then_some(Handle(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY : le handle vient d'un appel qui l'a ouvert, et n'est fermé
        // qu'ici.
        unsafe { CloseHandle(self.0) };
    }
}

/// Ce que le gestionnaire de tâches donne de chaque processus, sans l'ouvrir.
struct Listed {
    pid: u32,
    parent: u32,
    name: Vec<u16>,
}

/// `None` si le système refuse la liste (mémoire insuffisante, par exemple).
fn list() -> Option<Vec<Listed>> {
    // SAFETY : sans pointeur ; rend un handle ou INVALID_HANDLE_VALUE.
    let snapshot = Handle::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut listed = Vec::new();
    // SAFETY : `entry` est local et sa taille est déclarée.
    if unsafe { Process32FirstW(snapshot.0, &mut entry) } == 0 {
        return None;
    }
    let mut more = true;
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(entry.szExeFile.len());
        listed.push(Listed {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: entry.szExeFile[..len].to_vec(),
        });
        // SAFETY : idem.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    Some(listed)
}

/// Identifiant de sécurité (SID) du compte qui fait tourner un processus.
fn user_of(process: HANDLE) -> Option<Vec<u8>> {
    let mut raw: HANDLE = std::ptr::null_mut();
    // SAFETY : `raw` est local ; le jeton n'est demandé qu'en lecture.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) } == 0 {
        return None;
    }
    let token = Handle::new(raw)?;
    // Tampon aligné pour TOKEN_USER, assez grand pour tout SID.
    let mut buffer = [0u64; 16];
    let mut written = 0u32;
    // SAFETY : le tampon est local, aligné, et sa taille est déclarée.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast::<c_void>(),
            size_of_val(&buffer) as u32,
            &mut written,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY : le système a écrit un TOKEN_USER au début du tampon ; son SID
    // pointe dans ce même tampon, de longueur donnée par GetLengthSid.
    unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let sid = user.User.Sid;
        let len = GetLengthSid(sid) as usize;
        Some(std::slice::from_raw_parts(sid.cast::<u8>(), len).to_vec())
    }
}

fn image_path(process: HANDLE) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 32_768];
    let mut len = buffer.len() as u32;
    // SAFETY : le tampon est local et sa taille est déclarée.
    let ok = unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len)
    };
    (ok != 0 && len > 0)
        .then(|| PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len as usize])))
}

fn creation_time(process: HANDLE) -> Option<tdj_core::clock::Timestamp> {
    let mut times = [FILETIME::default(); 4];
    let [creation, exit, kernel, user] = &mut times;
    // SAFETY : les quatre FILETIME sont locaux.
    if unsafe { GetProcessTimes(process, creation, exit, kernel, user) } == 0 {
        return None;
    }
    filetime_to_timestamp(
        (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime),
    )
}

/// Ce qu'on retient d'un processus déjà vu.
struct Known {
    parent: u32,
    name: Vec<u16>,
    /// `None` : processus d'un autre compte, ou qu'on n'a pas le droit
    /// d'ouvrir.
    info: Option<ProcessInfo>,
}

/// Les processus de l'utilisateur qui fait tourner l'agent (FR-055).
///
/// La liste vient de Toolhelp à chaque sondage ; seul un processus nouveau
/// (pid, parent ou nom d'exécutable jamais vus ensemble) est ouvert.
pub struct WindowsProcesses {
    user: Vec<u8>,
    known: HashMap<u32, Known>,
}

impl WindowsProcesses {
    /// `None` si le compte de l'agent ne peut pas être lu.
    pub fn new() -> Option<WindowsProcesses> {
        // SAFETY : pseudo-handle du processus courant, à ne pas fermer.
        let user = user_of(unsafe { GetCurrentProcess() })?;
        Some(WindowsProcesses {
            user,
            known: HashMap::new(),
        })
    }

    /// Ouvre un processus neuf.
    fn open(&self, listed: &Listed) -> Opened {
        // SAFETY : sans pointeur ; rend un handle ou NULL.
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, listed.pid) };
        let Some(process) = Handle::new(raw) else {
            return Opened::NotOurs;
        };
        if user_of(process.0).as_deref() != Some(self.user.as_slice()) {
            return Opened::NotOurs;
        }
        let Some(exe_path) = image_path(process.0) else {
            return Opened::Retry;
        };
        Opened::Ours(ProcessInfo {
            pid: listed.pid,
            parent_pid: (listed.parent != 0).then_some(listed.parent),
            exe_path,
            started_at: creation_time(process.0),
            steam_app_id: None,
            runs_under_wine: false,
        })
    }
}

enum Opened {
    Ours(ProcessInfo),
    /// Processus d'un autre compte, ou qu'on n'a pas le droit d'ouvrir.
    NotOurs,
    /// Le nôtre, mais son chemin n'est pas encore lisible : au prochain
    /// sondage.
    Retry,
}

impl ProcessSource for WindowsProcesses {
    fn snapshot(&mut self) -> Vec<ProcessInfo> {
        // Une liste refusée n'est pas « tout s'est arrêté » : on rend ce
        // qu'on connaissait.
        let Some(listed) = list() else {
            return self.known.values().filter_map(|k| k.info.clone()).collect();
        };
        let mut known = HashMap::with_capacity(listed.len());
        let mut processes = Vec::new();
        for entry in listed {
            let reused = self
                .known
                .remove(&entry.pid)
                .filter(|k| k.parent == entry.parent && k.name == entry.name);
            let info = match reused {
                Some(k) => k.info,
                None => match self.open(&entry) {
                    Opened::Ours(info) => Some(info),
                    Opened::NotOurs => None,
                    Opened::Retry => continue,
                },
            };
            processes.extend(info.clone());
            known.insert(
                entry.pid,
                Known {
                    parent: entry.parent,
                    name: entry.name,
                    info,
                },
            );
        }
        self.known = known;
        processes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_sees_itself_once_with_its_executable() {
        let mut source = WindowsProcesses::new().expect("compte de l'agent");
        for _ in 0..2 {
            let processes = source.snapshot();
            let own = std::process::id();
            let mine: Vec<_> = processes.iter().filter(|p| p.pid == own).collect();
            assert_eq!(mine.len(), 1);
            let exe = std::env::current_exe().unwrap();
            assert_eq!(
                std::fs::canonicalize(&mine[0].exe_path).unwrap(),
                std::fs::canonicalize(exe).unwrap()
            );
            assert!(mine[0].started_at.is_some());
            assert!(mine[0].parent_pid.is_some());
            // Les services du système (PID 4) ne sont pas à l'utilisateur.
            assert!(processes.iter().all(|p| p.pid != 4));
        }
    }
}
