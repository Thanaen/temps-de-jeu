//! Processus du compte sous Linux (research.md R4, FR-057) : ceux de
//! [`SystemProcesses`], complétés pour Wine, Proton et Steam.
//!
//! Comme un gestionnaire de tâches, l'agent lit la ligne de commande de
//! deux sortes de processus seulement, une fois chacun :
//! - un processus Wine, dont l'exécutable est le chargeur de Wine : le jeu
//!   Windows est dans sa ligne de commande, et son préfixe dans la variable
//!   `WINEPREFIX` ;
//! - `reaper`, par lequel Steam lance chaque jeu, natif ou Proton : sa ligne
//!   de commande porte l'identifiant Steam (`AppId=…`), que ses descendants
//!   héritent.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tdj_core::clock::Timestamp;
use tdj_core::launcher::steam_app_id_from_cmdline;
use tdj_core::platform::{ProcessInfo, ProcessSource};

use crate::linux_rules::{WineProgram, is_steam_reaper, is_wine_loader, wine_path, wine_program};
use crate::processes::SystemProcesses;

/// Ce qu'on sait de plus d'un processus, lu à sa première apparition.
#[derive(Debug, Clone)]
enum Extra {
    Plain,
    /// `reaper` de Steam, et l'identifiant de sa ligne de commande.
    Reaper(Option<u32>),
    /// Processus Wine, et l'exécutable de son programme sur l'hôte.
    Wine(Option<PathBuf>),
}

/// Les processus de l'utilisateur qui fait tourner l'agent (FR-055).
pub struct LinuxProcesses {
    system: SystemProcesses,
    /// Par pid et heure de création, pour ne pas confondre un pid réutilisé.
    extras: HashMap<(u32, Option<Timestamp>), Extra>,
    home: Option<PathBuf>,
}

impl LinuxProcesses {
    /// `None` si le compte de l'agent ne peut pas être lu.
    pub fn new() -> Option<LinuxProcesses> {
        Some(LinuxProcesses {
            system: SystemProcesses::new()?,
            extras: HashMap::new(),
            home: dirs::home_dir(),
        })
    }

    fn extra(&self, process: &ProcessInfo) -> Extra {
        if is_steam_reaper(&process.exe_path) {
            Extra::Reaper(cmdline(process.pid).and_then(|argv| steam_app_id_from_cmdline(&argv)))
        } else if is_wine_loader(&process.exe_path) {
            Extra::Wine(self.wine_exe(process.pid))
        } else {
            Extra::Plain
        }
    }

    fn wine_exe(&self, pid: u32) -> Option<PathBuf> {
        let path = match wine_program(&cmdline(pid)?)? {
            WineProgram::Host(path) => path,
            WineProgram::Windows(windows) => {
                let prefix = wine_prefix(pid)
                    .or_else(|| self.home.as_ref().map(|home| home.join(".wine")))?;
                let path = wine_path(&windows, &prefix)?;
                match std::fs::canonicalize(&path.via_device) {
                    Ok(found) => return Some(found),
                    Err(_) => path.usual,
                }
            }
        };
        Some(std::fs::canonicalize(&path).unwrap_or(path))
    }
}

impl ProcessSource for LinuxProcesses {
    fn snapshot(&mut self) -> Vec<ProcessInfo> {
        let mut processes = self.system.snapshot();
        let extras: Vec<Extra> = processes
            .iter()
            .map(|process| {
                // Un programme Wine pas encore trouvé (ligne de commande pas
                // encore réécrite) est cherché de nouveau.
                self.extras
                    .remove(&(process.pid, process.started_at))
                    .filter(|extra| !matches!(extra, Extra::Wine(None)))
                    .unwrap_or_else(|| self.extra(process))
            })
            .collect();
        let lineage: HashMap<u32, (Option<u32>, Option<u32>)> = processes
            .iter()
            .zip(&extras)
            .map(|(process, extra)| {
                let app_id = match extra {
                    Extra::Reaper(app_id) => *app_id,
                    _ => None,
                };
                (process.pid, (process.parent_pid, app_id))
            })
            .collect();
        for (process, extra) in processes.iter_mut().zip(&extras) {
            process.steam_app_id = steam_ancestor(process.parent_pid, &lineage);
            if let Extra::Wine(exe) = extra {
                process.runs_under_wine = true;
                if let Some(exe) = exe {
                    process.exe_path = exe.clone();
                }
            }
        }
        self.extras = processes
            .iter()
            .zip(extras)
            .map(|(process, extra)| ((process.pid, process.started_at), extra))
            .collect();
        processes
    }
}

/// Identifiant Steam du plus proche `reaper` parmi les ancêtres.
fn steam_ancestor(
    mut parent: Option<u32>,
    by_pid: &HashMap<u32, (Option<u32>, Option<u32>)>,
) -> Option<u32> {
    // Borné : une boucle de pid réutilisés ne doit pas bloquer le sondage.
    for _ in 0..64 {
        let (grandparent, app_id) = by_pid.get(&parent?)?;
        if app_id.is_some() {
            return *app_id;
        }
        parent = *grandparent;
    }
    None
}

/// Ligne de commande (`/proc/<pid>/cmdline`, arguments séparés par des
/// zéros).
fn cmdline(pid: u32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(
        raw.split(|byte| *byte == 0)
            .filter(|arg| !arg.is_empty())
            .map(|arg| String::from_utf8_lossy(arg).into_owned())
            .collect(),
    )
}

/// `WINEPREFIX` d'un processus Wine (Proton le règle toujours) ; seule
/// variable lue.
fn wine_prefix(pid: u32) -> Option<PathBuf> {
    let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    raw.split(|byte| *byte == 0)
        .find_map(|var| var.strip_prefix(b"WINEPREFIX="))
        .filter(|value| !value.is_empty())
        .map(|value| Path::new(&*String::from_utf8_lossy(value)).to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_app_id_of_the_nearest_reaper() {
        // Steam (1) → reaper (2, AppId 1245620) → proton (3) → jeu (4).
        let by_pid = HashMap::from([
            (1, (Some(0), None)),
            (2, (Some(1), Some(1_245_620))),
            (3, (Some(2), None)),
            (4, (Some(3), None)),
            // Une boucle de parents.
            (8, (Some(9), None)),
            (9, (Some(8), None)),
        ]);
        assert_eq!(steam_ancestor(Some(3), &by_pid), Some(1_245_620));
        assert_eq!(steam_ancestor(Some(1), &by_pid), None);
        assert_eq!(steam_ancestor(Some(9), &by_pid), None);
        assert_eq!(steam_ancestor(None, &by_pid), None);
    }

    /// Un processus nommé comme le programme voulu, qui dort le temps du
    /// test ; tué à la fin.
    struct Sleeper(std::process::Child);

    impl Sleeper {
        /// Un test lancé en parallèle peut tenir, le temps d'un `fork`, le
        /// descripteur d'écriture de la copie : `exec` répond alors ETXTBSY.
        fn spawn(command: &mut std::process::Command) -> Sleeper {
            // Le shell attend sur `read` tant que le test garde le tube ouvert.
            command.stdin(std::process::Stdio::piped());
            for _ in 0..50 {
                match crate::test_forks::spawn(command) {
                    Ok(child) => return Sleeper(child),
                    Err(error) if error.raw_os_error() == Some(libc::ETXTBSY) => {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            panic!("copie toujours occupée");
        }
    }

    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    use std::os::unix::process::CommandExt as _;

    fn copy_of(program: &str, dir: &Path, name: &str) -> PathBuf {
        let copy = dir.join(name);
        std::fs::copy(program, &copy).unwrap();
        copy
    }

    fn find(source: &mut LinuxProcesses, wanted: impl Fn(&ProcessInfo) -> bool) -> ProcessInfo {
        // Le temps que le processus apparaisse ; et pas avant son `exec`,
        // dont `sysinfo` ne relit pas l'exécutable.
        std::thread::sleep(std::time::Duration::from_millis(200));
        for _ in 0..100 {
            if let Some(found) = source.snapshot().into_iter().find(&wanted) {
                return found;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("processus introuvable");
    }

    /// Steam lance chaque jeu par `reaper SteamLaunch AppId=… -- jeu`.
    #[test]
    fn a_game_launched_by_steam_carries_its_app_id() {
        let dir = tempfile::tempdir().unwrap();
        let reaper = copy_of("/bin/sh", dir.path(), "reaper");
        // Pas `/bin/sleep` : sous uutils (Ubuntu 26.04), un seul exécutable
        // choisit son outil d'après son nom, et une copie nommée autrement
        // s'arrête aussitôt. `read` est une commande interne du shell.
        let game = copy_of("/bin/sh", dir.path(), "jeu");
        let _steam = Sleeper::spawn(
            std::process::Command::new(&reaper)
                .arg("-c")
                .arg(format!("{} -c 'read x'; true", game.display()))
                .args(["SteamLaunch", "AppId=1245620", "--"]),
        );
        let mut source = LinuxProcesses::new().unwrap();
        let found = find(&mut source, |p| p.exe_path == game);
        assert_eq!(found.steam_app_id, Some(1_245_620));
        assert!(!found.runs_under_wine);
    }

    /// Un processus Wine : le chargeur de Wine pour exécutable, le chemin
    /// Windows du jeu dans sa ligne de commande.
    #[test]
    fn a_wine_process_is_its_windows_program() {
        let dir = tempfile::tempdir().unwrap();
        let loader = copy_of("/bin/sh", dir.path(), "wine64-preloader");
        let game = dir.path().join("Jeu.exe");
        std::fs::write(&game, b"").unwrap();
        let windows = format!("Z:{}", game.display()).replace('/', "\\");
        let _wine = Sleeper::spawn(
            std::process::Command::new(&loader)
                .arg0(windows)
                .args(["-c", "read x"])
                .env("WINEPREFIX", dir.path().join("pfx")),
        );
        let mut source = LinuxProcesses::new().unwrap();
        let game = std::fs::canonicalize(&game).unwrap();
        let found = find(&mut source, |p| p.runs_under_wine && p.exe_path == game);
        assert_eq!(found.steam_app_id, None);
    }

    #[test]
    fn the_agent_is_not_a_wine_process() {
        let mut source = LinuxProcesses::new().expect("sysinfo");
        let own = std::process::id();
        let me = source
            .snapshot()
            .into_iter()
            .find(|p| p.pid == own)
            .expect("le processus du test");
        assert!(!me.runs_under_wine);
        assert_eq!(me.steam_app_id, None);
    }
}
