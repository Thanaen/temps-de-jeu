//! Processus du compte sous Linux (research.md R4, FR-057), lus dans
//! `/proc` et complétés pour Wine, Proton et Steam.
//!
//! Un processus est lu une fois, à sa première apparition : son
//! exécutable, son parent et son heure de création. Aux sondages suivants,
//! la liste de `/proc` suffit : l'inode du dossier `/proc/<pid>` change si
//! le pid est réutilisé (docs/perf/boucle-de-suivi.md). Il peut aussi
//! changer sans cela, quand le noyau vide son cache : le processus est
//! alors relu, sans autre effet. Le parent est donc
//! celui de la première apparition, ce qui suffit à remonter jusqu'au
//! `reaper` de Steam : la chaîne est complète à ce moment-là, et
//! l'identifiant Steam trouvé est gardé.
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
use std::os::unix::fs::{DirEntryExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};

use tdj_core::clock::Timestamp;
use tdj_core::launcher::steam_app_id_from_cmdline;
use tdj_core::platform::{ProcessInfo, ProcessSource};

use crate::linux_rules::{WineProgram, is_steam_reaper, is_wine_loader, wine_path, wine_program};

/// Millisecondes par tic des champs de `/proc/<pid>/stat` : `USER_HZ` vaut
/// 100 sur x86-64 et ARM64 (ABI fixe, quel que soit `CONFIG_HZ`).
const TICK_MS: i64 = 10;

/// `kthreadd`, parent de tous les threads du noyau.
const KTHREADD: u32 = 2;

/// Ce qu'un sondage sait d'un pid, et l'inode de son dossier `/proc/<pid>`
/// quand il l'a lu.
#[derive(Debug)]
struct Seen {
    inode: u64,
    state: Read,
}

#[derive(Debug)]
enum Read {
    /// Un processus du compte, avec son exécutable.
    Ours(ProcessInfo),
    /// Le processus d'un autre compte, ou un thread du noyau : il ne
    /// deviendra pas un des nôtres.
    Foreign,
    /// Du compte, mais exécutable illisible pour l'instant (zombie, sortie
    /// en cours) : relu au sondage suivant.
    Unreadable,
}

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
    /// Propriétaire de `/proc/self` : le compte de l'agent.
    uid: u32,
    /// Démarrage de la machine, en millisecondes depuis l'époque, recalculé
    /// à chaque sondage.
    boot: Option<i64>,
    seen: HashMap<u32, Seen>,
    /// Par pid et heure de création, pour ne pas confondre un pid réutilisé.
    extras: HashMap<(u32, Option<Timestamp>), Extra>,
    home: Option<PathBuf>,
    /// Pids lus au dernier sondage : le garde-fou de la lecture unique.
    #[cfg(test)]
    read_last: Vec<u32>,
}

impl LinuxProcesses {
    /// `None` si le compte de l'agent ne peut pas être lu.
    pub fn new() -> Option<LinuxProcesses> {
        Some(LinuxProcesses {
            uid: std::fs::metadata("/proc/self").ok()?.uid(),
            boot: None,
            seen: HashMap::new(),
            extras: HashMap::new(),
            home: dirs::home_dir(),
            #[cfg(test)]
            read_last: Vec::new(),
        })
    }

    /// Les processus du compte : la liste de `/proc`, et la lecture de ceux
    /// qui n'y étaient pas au sondage d'avant.
    fn scan(&mut self) -> Vec<ProcessInfo> {
        #[cfg(test)]
        self.read_last.clear();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        self.boot = boot_ms();
        let mut seen = HashMap::with_capacity(self.seen.len());
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse().ok())
            else {
                continue;
            };
            // L'inode vient de la liste elle-même, sans appel de plus.
            let inode = entry.ino();
            let state = match self.seen.remove(&pid) {
                Some(known) if known.inode == inode && !matches!(known.state, Read::Unreadable) => {
                    known.state
                }
                _ => self.read(pid),
            };
            seen.insert(pid, Seen { inode, state });
        }
        self.seen = seen;
        self.seen
            .values()
            .filter_map(|seen| match &seen.state {
                Read::Ours(info) => Some(info.clone()),
                Read::Foreign | Read::Unreadable => None,
            })
            .collect()
    }

    /// Ce que montre un gestionnaire de tâches (FR-041) : le compte,
    /// l'exécutable, le parent et l'heure de création.
    fn read(&mut self, pid: u32) -> Read {
        #[cfg(test)]
        self.read_last.push(pid);
        let dir = PathBuf::from(format!("/proc/{pid}"));
        match std::fs::metadata(&dir) {
            Ok(meta) if meta.uid() == self.uid => {}
            // Disparu entre la liste et la lecture : la prochaine liste le dira.
            Err(_) => return Read::Unreadable,
            Ok(_) => return Read::Foreign,
        }
        let Some((parent, ticks)) = std::fs::read(dir.join("stat"))
            .ok()
            .as_deref()
            .and_then(parent_and_start)
        else {
            return Read::Unreadable;
        };
        // Les threads du noyau (`kthreadd`, pid 2, et ses enfants) n'auront
        // jamais d'exécutable : un agent lancé en root ne les relit pas.
        if pid == KTHREADD || parent == KTHREADD {
            return Read::Foreign;
        }
        match std::fs::read_link(dir.join("exe")) {
            Ok(exe_path) if !exe_path.as_os_str().is_empty() => Read::Ours(ProcessInfo {
                pid,
                parent_pid: (parent != 0).then_some(parent),
                exe_path,
                started_at: started_at(self.boot, ticks),
                steam_app_id: None,
                runs_under_wine: false,
            }),
            _ => Read::Unreadable,
        }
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
        let mut processes = self.scan();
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
            if process.steam_app_id.is_none() {
                process.steam_app_id = steam_ancestor(process.parent_pid, &lineage);
                // Gardé : le parent lu une fois peut disparaître ensuite.
                if let (
                    Some(app_id),
                    Some(Seen {
                        state: Read::Ours(info),
                        ..
                    }),
                ) = (process.steam_app_id, self.seen.get_mut(&process.pid))
                {
                    info.steam_app_id = Some(app_id);
                }
            }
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

/// Parent et heure de création (en tics depuis le démarrage) de
/// `/proc/<pid>/stat`. Le nom du programme, entre parenthèses, peut en
/// contenir, et n'est pas forcément de l'UTF-8 (coupé à 15 octets) : les
/// champs se comptent après la dernière, et ne sont que des nombres.
fn parent_and_start(stat: &[u8]) -> Option<(u32, u64)> {
    let after = &stat[stat.iter().rposition(|byte| *byte == b')')? + 1..];
    let fields: Vec<&str> = std::str::from_utf8(after)
        .ok()?
        .split_whitespace()
        .collect();
    // Champs 4 (ppid) et 22 (starttime) de proc(5), comptés après `state` (3).
    Some((fields.get(1)?.parse().ok()?, fields.get(19)?.parse().ok()?))
}

/// Démarrage de la machine sur l'horloge murale : l'heure moins le temps
/// écoulé depuis, veille comprise (`CLOCK_BOOTTIME`, l'horloge de
/// `starttime`). Recalculé, il suit un réglage de l'heure, que `btime` de
/// `/proc/stat` lu une fois ignorerait ; il est aussi à la milliseconde, et
/// non à la seconde.
#[allow(unsafe_code)]
fn boot_ms() -> Option<i64> {
    let mut since_boot = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY : `clock_gettime` n'écrit que dans `since_boot`, qui vit ici.
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut since_boot) } != 0 {
        return None;
    }
    let since_boot = std::time::Duration::new(
        u64::try_from(since_boot.tv_sec).ok()?,
        u32::try_from(since_boot.tv_nsec).ok()?,
    );
    let boot = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .checked_sub(since_boot)?;
    i64::try_from(boot.as_millis()).ok()
}

/// Démarrage de la machine et tics depuis.
fn started_at(boot: Option<i64>, ticks: u64) -> Option<Timestamp> {
    let since_boot = i64::try_from(ticks).ok()?.checked_mul(TICK_MS)?;
    Some(Timestamp(boot?.checked_add(since_boot)?))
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
        // après lequel l'exécutable n'est pas relu.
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
    fn a_process_is_read_once_then_only_listed() {
        let dir = tempfile::tempdir().unwrap();
        let program = copy_of("/bin/sh", dir.path(), "programme");
        let sleeper = Sleeper::spawn(std::process::Command::new(&program).args(["-c", "read x"]));
        let pid = sleeper.0.id();
        let mut source = LinuxProcesses::new().unwrap();
        let first = find(&mut source, |p| p.pid == pid);
        assert!(source.read_last.contains(&pid));
        // Garde-fou : au sondage suivant, ni lecture du processus, ni
        // changement de ce qu'il en est dit.
        let again = source.snapshot().into_iter().find(|p| p.pid == pid);
        assert!(!source.read_last.contains(&pid));
        let again = again.expect("toujours là");
        assert_eq!(
            (again.exe_path, again.parent_pid, again.started_at),
            (first.exe_path, first.parent_pid, first.started_at)
        );
        assert_eq!(again.parent_pid, Some(std::process::id()));
        // Parti : il quitte la liste.
        drop(sleeper);
        assert!(!source.snapshot().iter().any(|p| p.pid == pid));
    }

    #[test]
    fn parent_and_start_are_counted_after_the_last_parenthesis() {
        let stat =
            b"4242 (a) b (c)) S 17 4242 4242 0 -1 4194304 0 0 0 0 0 0 0 0 20 0 1 0 98765 0 0";
        assert_eq!(parent_and_start(stat), Some((17, 98_765)));
        assert_eq!(parent_and_start(b"4242 (court) S 17"), None);
        // Un nom coupé au milieu d'un caractère : pas de l'UTF-8.
        let mut cut = b"4243 (aventure_\xc3".to_vec();
        cut.extend_from_slice(b") S 1 4243 4243 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 555 0 0");
        assert_eq!(parent_and_start(&cut), Some((1, 555)));
    }

    #[test]
    fn creation_is_the_boot_plus_the_ticks() {
        assert_eq!(
            started_at(Some(1_700_000_000_250), 12_345),
            Some(Timestamp(1_700_000_123_700))
        );
        assert_eq!(started_at(None, 12_345), None);
    }

    #[test]
    fn creation_is_read_on_the_wall_clock() {
        let wall = || {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap();
            i64::try_from(now.as_millis()).unwrap()
        };
        let mut source = LinuxProcesses::new().unwrap();
        let before = wall();
        let sleeper = Sleeper::spawn(std::process::Command::new("/bin/sh").args(["-c", "read x"]));
        let after = wall();
        let pid = sleeper.0.id();
        let created = find(&mut source, |p| p.pid == pid)
            .started_at
            .expect("heure de création")
            .0;
        // Les tics de `starttime` sont de 10 ms, tronqués.
        assert!(
            (before - 20..=after + 5).contains(&created),
            "créé à {created}, lancé entre {before} et {after}"
        );
    }

    #[test]
    fn the_agent_is_not_a_wine_process() {
        let mut source = LinuxProcesses::new().expect("/proc");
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
