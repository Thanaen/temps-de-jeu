//! Vérification de mise à jour (FR-038) : au plus une fois par jour, sur un
//! fil à part pour ne jamais retenir un sondage, et seulement si « Accès à
//! Internet » est actif (FR-036). La dernière version vue est gardée en base
//! : l'app la signale dès son lancement, sans attendre la prochaine requête.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use tdj_net::update::Fetched;
use tdj_store::Store;

use crate::report;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Début de la dernière requête, en millisecondes : une requête ratée compte.
const CHECKED_AT: &str = "update_checked_at";
const ETAG: &str = "update_etag";
/// Étiquette de la dernière version publiée.
const LATEST: &str = "update_latest";

/// Demande la dernière version, avec l'`ETag` de la réponse précédente.
pub type Fetch = Arc<dyn Fn(Option<String>) -> Result<Fetched, String> + Send + Sync>;

pub struct Updates {
    current: &'static str,
    fetch: Fetch,
    pending: Option<Receiver<Result<Fetched, String>>>,
    /// Gardé ici aussi : une écriture ratée en base ne doit pas faire
    /// repartir une requête à chaque sondage.
    checked_at: Option<i64>,
    latest: Option<String>,
}

impl Updates {
    /// `current` : la version de l'app.
    pub fn new(store: &Store, current: &'static str, fetch: Fetch) -> Updates {
        Updates {
            current,
            fetch,
            pending: None,
            checked_at: read(store, CHECKED_AT).and_then(|at| at.parse().ok()),
            latest: read(store, LATEST),
        }
    }

    /// GitHub Releases, par `tdj_net`. Dans un build de débogage,
    /// `TDJ_UPDATE_URL` remplace l'adresse.
    pub fn github() -> Fetch {
        let url = std::env::var(tdj_net::update::URL_ENV)
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .unwrap_or_else(|| tdj_net::update::LATEST_RELEASE.to_owned());
        let client = tdj_net::Client::new();
        Arc::new(move |etag| {
            tdj_net::update::latest_release(&client, &url, etag.as_deref())
                .map_err(|e| e.to_string())
        })
    }

    /// À chaque sondage : range la réponse arrivée, ou lance la requête du
    /// jour. `now_ms` : l'heure du système.
    pub fn poll(&mut self, store: &Store, now_ms: i64) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(answer) => {
                    self.pending = None;
                    self.keep(store, answer);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    report("vérification de mise à jour : interrompue");
                }
            }
            return;
        }
        if !due(self.checked_at, now_ms) || !internet_access(store) {
            return;
        }
        // Noté avant la requête : un agent relancé entre-temps n'en refait
        // pas une le même jour.
        self.checked_at = Some(now_ms);
        write(store, CHECKED_AT, &now_ms.to_string());
        let (answer, pending) = mpsc::channel();
        let (fetch, etag) = (Arc::clone(&self.fetch), read(store, ETAG));
        std::thread::spawn(move || {
            let _ = answer.send(fetch(etag));
        });
        self.pending = Some(pending);
    }

    fn keep(&mut self, store: &Store, answer: Result<Fetched, String>) {
        let (latest, etag) = match answer {
            Ok(Fetched::NotModified) => return,
            Ok(Fetched::Latest { tag, etag }) => (Some(tag), etag),
            Ok(Fetched::NoRelease) => (None, None),
            Err(e) => {
                report(format!("vérification de mise à jour : {e}"));
                return;
            }
        };
        // L'`ETag` ne part en base qu'avec sa version : seul, il ferait
        // garder par les réponses 304 une version qui n'y est pas.
        if write(store, LATEST, latest.as_deref().unwrap_or("")) {
            write(store, ETAG, etag.as_deref().unwrap_or(""));
        }
        self.latest = latest;
    }

    /// La version à signaler dans la fenêtre, plus récente que l'app.
    pub fn available(&self) -> Option<String> {
        newer(self.current, self.latest.as_deref()?)
    }
}

/// Une valeur d'`app_state` ; vide vaut absente.
fn read(store: &Store, key: &str) -> Option<String> {
    store
        .app_state(key)
        .inspect_err(|e| report(format!("lecture de {key} : {e}")))
        .ok()
        .flatten()
        .filter(|value| !value.is_empty())
}

fn write(store: &Store, key: &str, value: &str) -> bool {
    store
        .set_app_state(key, value)
        .inspect_err(|e| report(format!("écriture de {key} : {e}")))
        .is_ok()
}

/// Illisible, le réglage vaut coupé : pas de requête sur un doute.
fn internet_access(store: &Store) -> bool {
    store
        .internet_access()
        .inspect_err(|e| report(format!("lecture de l'accès à Internet : {e}")))
        .unwrap_or(false)
}

/// Un jour depuis la dernière requête, ou une horloge revenue en arrière.
fn due(checked_at: Option<i64>, now_ms: i64) -> bool {
    checked_at.is_none_or(|at| now_ms - at >= DAY_MS || now_ms < at)
}

/// La version d'une étiquette de GitHub (`v1.2.0` → `1.2.0`), si elle est
/// plus récente que `current`. Une étiquette illisible ou de pré-version
/// (`-beta.1`) n'est jamais plus récente ; une version publiée l'est d'une
/// pré-version de même numéro.
fn newer(current: &str, tag: &str) -> Option<String> {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let (theirs, false) = parse(version)? else {
        return None;
    };
    let (ours, ours_pre) = parse(current)?;
    (theirs > ours || (theirs == ours && ours_pre)).then(|| version.to_owned())
}

/// `majeur.mineur.correctif`, les nombres manquants à zéro, et s'il s'agit
/// d'une pré-version. Des métadonnées (`+abc`) ne comptent pas.
fn parse(version: &str) -> Option<([u64; 3], bool)> {
    let version = version.split('+').next()?;
    let (core, pre) = match version.split_once('-') {
        Some((core, _)) => (core, true),
        None => (version, false),
    };
    let mut parts = core.split('.');
    let mut out = [0; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        match parts.next() {
            Some(part) => *slot = part.parse().ok()?,
            None if i > 0 => break,
            None => return None,
        }
    }
    parts.next().is_none().then_some((out, pre))
}

#[cfg(test)]
mod tests;
