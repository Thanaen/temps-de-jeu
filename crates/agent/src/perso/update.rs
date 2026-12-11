//! Toutes les heures, l'agent cherche une version plus récente dans le dépôt
//! privé et la pose sur le disque. Dès qu'aucune session n'est ouverte, il
//! remplace son propre exécutable, lance le nouvel agent et s'arrête.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use tdj_net::perso::Repo;
use tdj_platform::ipc::{BindError, Endpoint, Server};
use tdj_platform::spawn::{AGENT_ARG, spawn_detached};

use super::log;
use crate::report;

/// Copie de l'exécutable remplacé, dans le dossier du build perso.
const PREVIOUS: &str = "precedent";

/// Nom de l'exécutable dans chaque version publiée.
const ASSET: &str = if cfg!(windows) {
    "temps-de-jeu.exe"
} else {
    "temps-de-jeu"
};

const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

/// Ajouté à `--agent` par l'agent qui vient de se remplacer : le nouveau
/// attend que l'ancien ait rendu la place d'instance unique.
const RESTART_ARG: &str = "--restart";
const RESTART_WAIT: Duration = Duration::from_secs(30);

/// Une version téléchargée, vérifiée, prête à remplacer celle en marche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Staged {
    pub number: u64,
    pub path: PathBuf,
    pub sha256: [u8; 32],
}

/// Cherche une version plus récente que le numéro donné et la pose sur le
/// disque.
pub(super) type Fetch = Arc<dyn Fn(u64) -> Result<Option<Staged>, String> + Send + Sync>;

pub(super) struct SelfUpdate {
    build: u64,
    dir: PathBuf,
    fetch: Fetch,
    next: Instant,
    pending: Option<Receiver<Result<Option<Staged>, String>>>,
    staged: Option<Staged>,
    /// La version posée attend la fin d'une session de jeu ; noté une fois.
    waiting: bool,
}

impl SelfUpdate {
    pub fn new(build: u64, dir: PathBuf, fetch: Fetch) -> SelfUpdate {
        clear_downloads(&dir, None);
        SelfUpdate {
            build,
            dir,
            fetch,
            next: Instant::now(),
            pending: None,
            staged: None,
            waiting: false,
        }
    }

    /// À chaque sondage : range la réponse arrivée, ou lance la recherche
    /// de l'heure.
    pub fn poll(&mut self, online: bool, now: Instant) {
        if let Some(pending) = &self.pending {
            let answer = match pending.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("recherche interrompue".to_owned()),
            };
            self.pending = None;
            match answer {
                Ok(Some(staged)) => {
                    log(&format_args!("version {} téléchargée", staged.number));
                    self.waiting = false;
                    clear_downloads(&self.dir, Some(&staged.path));
                    self.staged = Some(staged);
                }
                Ok(None) => {}
                Err(e) => report(format!("build perso : {e}")),
            }
            return;
        }
        if now < self.next || !online {
            return;
        }
        self.next = now + CHECK_EVERY;
        let newer_than = self.staged.as_ref().map_or(self.build, |s| s.number);
        let fetch = Arc::clone(&self.fetch);
        let (answer, pending) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = answer.send(fetch(newer_than));
        });
        self.pending = Some(pending);
    }

    /// Si une version attend et que `idle` le permet (aucune session
    /// ouverte, pour ne pas en couper une) : remplace l'exécutable et lance
    /// le nouvel agent. `true` : l'agent en marche doit s'arrêter. En cas
    /// d'échec, il continue sur l'ancienne version, et l'exécutable sur le
    /// disque reste utilisable.
    pub fn restart(&mut self, idle: impl FnOnce() -> bool) -> bool {
        let Some(number) = self.staged.as_ref().map(|s| s.number) else {
            return false;
        };
        if !idle() {
            if !self.waiting {
                self.waiting = true;
                log(&format_args!(
                    "version {number} : attend la fin de la session de jeu"
                ));
            }
            return false;
        }
        let Some(staged) = self.staged.take() else {
            return false;
        };
        self.waiting = false;
        log(&format_args!("remplacement par la version {number}"));
        let replaced = std::env::current_exe()
            .map_err(|e| format!("exécutable en marche : {e}"))
            .and_then(|exe| replace(&exe, &staged, &self.dir.join(PREVIOUS)).map(|()| exe));
        let _ = std::fs::remove_file(&staged.path);
        let exe = match replaced {
            Ok(exe) => exe,
            Err(e) => {
                report(format!("build perso : remplacement raté : {e}"));
                return false;
            }
        };
        // Lancé avant l'arrêt : s'il ne part pas, l'ancien agent continue de
        // suivre. Le nouveau attend que l'ancien ait rendu le socket.
        match spawn_detached(&exe, [AGENT_ARG, RESTART_ARG]) {
            Ok(()) => {
                log(&format_args!(
                    "version {number} lancée, arrêt de l'ancien agent"
                ));
                true
            }
            Err(e) => {
                report(format!("build perso : relance ratée : {e}"));
                false
            }
        }
    }
}

/// Remplace `exe` par la version posée. Une copie de `exe` est gardée dans
/// `previous` : sous Windows, `self_replace` met l'exécutable en marche de
/// côté avant de copier le nouveau, et un échec entre les deux laisserait le
/// chemin vide.
fn replace(exe: &Path, staged: &Staged, previous: &Path) -> Result<(), String> {
    let bytes = std::fs::read(&staged.path).map_err(|e| format!("version posée : {e}"))?;
    if !tdj_net::perso::matches(&bytes, &staged.sha256) {
        return Err("la version posée a changé depuis son téléchargement".to_owned());
    }
    std::fs::copy(exe, previous).map_err(|e| format!("copie de l'exécutable : {e}"))?;
    self_replace::self_replace(&staged.path).map_err(|e| {
        if !exe.exists() {
            let _ = std::fs::copy(previous, exe);
        }
        e.to_string()
    })
}

/// Supprime les versions téléchargées, sauf `keep`. Appelé du fil principal
/// seulement : la recherche n'efface jamais une version qu'il s'apprête à
/// installer.
fn clear_downloads(dir: &Path, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if Some(path.as_path()) != keep && entry.file_name() != PREVIOUS {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// La recherche sur GitHub, par `tdj_net`. `online` : « Accès à Internet »,
/// relu avant le téléchargement (FR-036).
pub(super) fn github(repo: Repo, dir: PathBuf, online: Arc<AtomicBool>) -> Fetch {
    let client = tdj_net::Client::new();
    Arc::new(move |newer_than| {
        let Some(build) =
            tdj_net::perso::latest(&client, &repo, ASSET).map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        if build.number <= newer_than {
            return Ok(None);
        }
        if !online.load(Ordering::Relaxed) {
            return Err(tdj_net::Error::Cut.to_string());
        }
        let bytes = tdj_net::perso::download(&client, &repo, &build).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}-{ASSET}", build.number));
        write_executable(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Some(Staged {
            number: build.number,
            path,
            sha256: build.sha256,
        }))
    })
}

fn write_executable(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Après un remplacement, l'ancien agent met quelques instants à sortir :
/// le nouveau réessaie tant qu'il trouve la place prise. Sous Windows, une
/// place qui se libère pendant l'essai donne une erreur d'entrée-sortie
/// plutôt que « déjà pris » : réessayée aussi.
pub fn bind(endpoint: &Endpoint) -> Result<Server, BindError> {
    let restarted = std::env::args().any(|arg| arg == RESTART_ARG);
    let until = Instant::now() + RESTART_WAIT;
    loop {
        match Server::bind(endpoint) {
            Err(_) if restarted && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(250));
            }
            bound => return bound,
        }
    }
}

#[cfg(test)]
mod tests;
