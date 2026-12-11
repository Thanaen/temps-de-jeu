//! Le build perso installé : sa configuration, son journal, et ce qu'il
//! fait à chaque sondage (mise à jour, données du jour, retours).
//!
//! Inactif sans numéro de build (`TDJ_PERSO_BUILD`, posé par la CI), sans
//! `perso.toml` dans le dossier de données, ou avec un dossier de données de
//! test (`TDJ_DATA_DIR`). Rien ne part quand « Accès à Internet » est coupé
//! (FR-036).

use std::fmt::Display;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use serde::Deserialize;
use tdj_net::perso::Repo;
use tdj_store::Store;
use tdj_store::perso::CONFIG_FILE;

use super::reports::{self, Reports};
use super::update::{self, SelfUpdate};
use crate::report;

/// Numéro du build en marche, posé par la CI ; absent d'un build local, qui
/// reste donc inactif.
const BUILD: Option<&str> = option_env!("TDJ_PERSO_BUILD");

const LOG_FILE: &str = "agent.log";
/// Au-delà, le journal passe en `agent.log.1` et repart de zéro.
const LOG_LIMIT: u64 = 1024 * 1024;

/// Le journal, une fois le build perso chargé.
static LOG: OnceLock<PathBuf> = OnceLock::new();

#[derive(Deserialize)]
struct Config {
    /// `propriétaire/nom`.
    repo: Option<String>,
    token: String,
    /// Remplace l'adresse du dépôt dans l'API de GitHub : un serveur local,
    /// pour essayer le build perso de bout en bout.
    api: Option<String>,
}

pub struct Perso {
    update: SelfUpdate,
    reports: Reports,
    /// « Accès à Internet », lu par les fils qui envoient avant chaque
    /// requête.
    online: Arc<AtomicBool>,
}

impl Perso {
    /// `None` hors du build perso installé.
    pub fn load() -> Option<Perso> {
        let build = BUILD?.parse().ok()?;
        let (data, dir) = tdj_store::perso::installed()?;
        let text = std::fs::read_to_string(data.join(CONFIG_FILE)).ok()?;
        start_log(&dir);
        // Sans le détail de l'erreur, qui recopie la ligne fautive : ce
        // pourrait être celle du jeton, et le journal part dans le dépôt.
        let Ok(config) = toml::from_str::<Config>(&text) else {
            report(format!("build perso : {CONFIG_FILE} illisible"));
            return None;
        };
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
        log(&format_args!(
            "agent du build {build} démarré (pid {})",
            std::process::id()
        ));
        let online = Arc::new(AtomicBool::new(false));
        let versions = dir.join("versions");
        let send = reports::github(repo.clone(), build, dir.clone(), Arc::clone(&online));
        Some(Perso {
            update: SelfUpdate::new(
                build,
                versions.clone(),
                update::github(repo, versions, Arc::clone(&online)),
            ),
            reports: Reports::new(dir, send),
            online,
        })
    }

    /// À chaque sondage.
    pub fn poll(&mut self, store: &Store, online: bool, now: Instant) {
        self.set_online(online);
        self.update.poll(online, now);
        self.reports
            .poll(store, online, now, jiff::Timestamp::now());
    }

    /// « Accès à Internet » vient de changer : les requêtes pas encore
    /// parties ne partent pas.
    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::Relaxed);
    }

    /// Voir [`SelfUpdate::restart`].
    pub fn restart(&mut self, idle: impl FnOnce() -> bool) -> bool {
        self.update.restart(idle)
    }
}

/// L'agent s'arrête normalement (mise à jour, « Quitter ») : un journal qui
/// s'interrompt sans cette ligne dit que le processus a été tué, ou que
/// Windows a fermé la session (tao quitte alors sans rien libérer).
impl Drop for Perso {
    fn drop(&mut self) {
        log(&format_args!(
            "arrêt de l'agent (pid {})",
            std::process::id()
        ));
    }
}

/// Ouvre le journal, et y fait aussi écrire une panique.
fn start_log(dir: &Path) {
    if std::fs::create_dir_all(dir).is_err() || LOG.set(dir.join(LOG_FILE)).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(&format_args!("panique : {info}"));
        previous(info);
    }));
}

/// Ajoute une ligne horodatée au journal du build perso, s'il est ouvert.
pub fn log(line: &dyn Display) {
    let Some(path) = LOG.get() else {
        return;
    };
    if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_LIMIT) {
        let _ = std::fs::rename(path, path.with_extension("log.1"));
    }
    // Une seule écriture par ligne : l'agent qui se remplace et le nouveau
    // écrivent au même moment.
    let text = format!("{} {line}\n", jiff::Timestamp::now());
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(text.as_bytes());
    }
}

/// Le journal et son prédécesseur, pour les données du jour.
pub(super) fn log_files(dir: &Path) -> [PathBuf; 2] {
    let path = dir.join(LOG_FILE);
    [path.with_extension("log.1"), path]
}
