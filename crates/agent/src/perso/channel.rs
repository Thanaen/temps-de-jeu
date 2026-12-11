//! Toutes les heures, l'agent cherche une version plus récente dans le dépôt
//! privé et la pose sur le disque. Dès qu'aucune session n'est ouverte, il
//! remplace son propre exécutable, lance le nouvel agent et s'arrête.
//!
//! Inactif sans numéro de build (`TDJ_PERSO_BUILD`, posé par la CI), sans
//! `perso.toml` dans le dossier de données, avec un dossier de données de
//! test (`TDJ_DATA_DIR`), ou quand « Accès à Internet » est coupé (FR-036).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tdj_net::perso::Repo;
use tdj_platform::ipc::{BindError, Endpoint, Server};
use tdj_platform::spawn::{AGENT_ARG, spawn_detached};

use crate::report;

/// Numéro du build en marche, posé par la CI ; absent d'un build local, qui
/// ne se remplace donc jamais.
const BUILD: Option<&str> = option_env!("TDJ_PERSO_BUILD");

/// Le dépôt et son jeton, posés à la main dans le dossier de données.
const CONFIG_FILE: &str = "perso.toml";
/// Sous-dossier des données : la version téléchargée, et une copie de
/// l'exécutable remplacé.
const DIR: &str = "perso";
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

#[derive(Deserialize)]
struct Config {
    /// `propriétaire/nom`.
    repo: Option<String>,
    token: String,
    /// Remplace l'adresse du dépôt dans l'API de GitHub : un serveur local,
    /// pour essayer le remplacement de bout en bout.
    api: Option<String>,
}

/// Une version téléchargée, vérifiée, prête à remplacer celle en marche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Staged {
    pub number: u64,
    pub path: PathBuf,
    pub sha256: [u8; 32],
}

/// Cherche une version plus récente que le numéro donné et la pose sur le
/// disque. Le drapeau dit si « Accès à Internet » est encore actif.
pub(super) type Fetch =
    Arc<dyn Fn(u64, &AtomicBool) -> Result<Option<Staged>, String> + Send + Sync>;

pub struct SelfUpdate {
    build: u64,
    dir: PathBuf,
    fetch: Fetch,
    online: Arc<AtomicBool>,
    next: Instant,
    pending: Option<Receiver<Result<Option<Staged>, String>>>,
    staged: Option<Staged>,
}

impl SelfUpdate {
    /// `None` hors du build perso installé.
    pub fn load() -> Option<SelfUpdate> {
        let build = BUILD?.parse().ok()?;
        if tdj_store::data_dir_overridden() {
            return None;
        }
        let data = tdj_store::data_dir().ok()?;
        let text = std::fs::read_to_string(data.join(CONFIG_FILE)).ok()?;
        let config: Config = toml::from_str(&text)
            .inspect_err(|e| report(format!("build perso : {CONFIG_FILE} illisible : {e}")))
            .ok()?;
        let Some(api) = config
            .api
            .or_else(|| config.repo.as_deref().map(tdj_net::perso::github_api))
        else {
            report(format!(
                "build perso : ni `repo` ni `api` dans {CONFIG_FILE}"
            ));
            return None;
        };
        let repo = Repo {
            api,
            token: config.token,
        };
        let dir = data.join(DIR);
        Some(SelfUpdate::new(build, dir.clone(), github(repo, dir)))
    }

    pub(super) fn new(build: u64, dir: PathBuf, fetch: Fetch) -> SelfUpdate {
        clear_downloads(&dir, None);
        SelfUpdate {
            build,
            dir,
            fetch,
            online: Arc::new(AtomicBool::new(false)),
            next: Instant::now(),
            pending: None,
            staged: None,
        }
    }

    /// À chaque sondage : range la réponse arrivée, ou lance la recherche
    /// de l'heure.
    pub fn poll(&mut self, online: bool, now: Instant) {
        self.set_online(online);
        if let Some(pending) = &self.pending {
            let answer = match pending.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("recherche interrompue".to_owned()),
            };
            self.pending = None;
            match answer {
                Ok(Some(staged)) => {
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
        let (fetch, online) = (Arc::clone(&self.fetch), Arc::clone(&self.online));
        let (answer, pending) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = answer.send(fetch(newer_than, &online));
        });
        self.pending = Some(pending);
    }

    /// « Accès à Internet » vient de changer : un téléchargement pas encore
    /// parti ne part pas (FR-036).
    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::Relaxed);
    }

    /// Si une version attend et que `idle` le permet (aucune session
    /// ouverte, pour ne pas en couper une) : remplace l'exécutable et lance
    /// le nouvel agent. `true` : l'agent en marche doit s'arrêter. En cas
    /// d'échec, il continue sur l'ancienne version, et l'exécutable sur le
    /// disque reste utilisable.
    pub fn restart(&mut self, idle: impl FnOnce() -> bool) -> bool {
        if self.staged.is_none() || !idle() {
            return false;
        }
        let Some(staged) = self.staged.take() else {
            return false;
        };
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
            Ok(()) => true,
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

/// La recherche sur GitHub, par `tdj_net`.
fn github(repo: Repo, dir: PathBuf) -> Fetch {
    let client = tdj_net::Client::new();
    Arc::new(move |newer_than, online| {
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
