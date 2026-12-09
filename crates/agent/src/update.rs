//! Vérification de mise à jour (FR-038) : au plus une fois par jour, sur un
//! fil à part pour ne jamais retenir un sondage, et seulement si « Accès à
//! Internet » est actif (FR-036). La dernière version vue est gardée en base
//! : l'app la signale dès son lancement, sans attendre la prochaine requête.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use tdj_net::update::{Fetched, newer};
use tdj_store::Store;

use crate::report;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Réglage « Accès à Internet » (table `setting`) : coupé à `0`, actif
/// sinon, ligne absente comprise. L'écran Réglages l'écrira (L19).
const INTERNET_ACCESS: &str = "internet_access";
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
    latest: Option<String>,
}

impl Updates {
    /// `current` : la version de l'app.
    pub fn new(store: &Store, current: &'static str, fetch: Fetch) -> Updates {
        Updates {
            current,
            fetch,
            pending: None,
            latest: read(store, LATEST),
        }
    }

    /// GitHub Releases, par `tdj_net`, ou l'adresse de `TDJ_UPDATE_URL`.
    pub fn github() -> Fetch {
        let url = std::env::var(tdj_net::update::URL_ENV)
            .unwrap_or_else(|_| tdj_net::update::LATEST_RELEASE.to_owned());
        Arc::new(move |etag| {
            tdj_net::update::latest_release(&url, etag.as_deref()).map_err(|e| e.to_string())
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
                Err(TryRecvError::Disconnected) => self.pending = None,
            }
            return;
        }
        if !internet_access(store) || !due(read(store, CHECKED_AT), now_ms) {
            return;
        }
        // Noté avant la requête : un agent relancé entre-temps n'en refait
        // pas une le même jour.
        write(store, CHECKED_AT, &now_ms.to_string());
        let (answer, pending) = mpsc::channel();
        let (fetch, etag) = (Arc::clone(&self.fetch), read(store, ETAG));
        std::thread::spawn(move || {
            let _ = answer.send(fetch(etag));
        });
        self.pending = Some(pending);
    }

    fn keep(&mut self, store: &Store, answer: Result<Fetched, String>) {
        match answer {
            Ok(Fetched::NotModified) => {}
            Ok(Fetched::Latest { tag, etag }) => {
                write(store, LATEST, &tag);
                write(store, ETAG, etag.as_deref().unwrap_or(""));
                self.latest = Some(tag);
            }
            Ok(Fetched::NoRelease) => {
                write(store, LATEST, "");
                write(store, ETAG, "");
                self.latest = None;
            }
            Err(e) => report(format!("vérification de mise à jour : {e}")),
        }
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

fn write(store: &Store, key: &str, value: &str) {
    if let Err(e) = store.set_app_state(key, value) {
        report(format!("écriture de {key} : {e}"));
    }
}

fn internet_access(store: &Store) -> bool {
    match store.setting(INTERNET_ACCESS) {
        Ok(value) => value.as_deref() != Some("0"),
        Err(e) => {
            report(format!("lecture de {INTERNET_ACCESS} : {e}"));
            false
        }
    }
}

/// Un jour depuis la dernière requête, ou une horloge revenue en arrière.
fn due(checked_at: Option<String>, now_ms: i64) -> bool {
    match checked_at.and_then(|at| at.parse::<i64>().ok()) {
        Some(at) => now_ms - at >= DAY_MS || now_ms < at,
        None => true,
    }
}

#[cfg(test)]
mod tests;
