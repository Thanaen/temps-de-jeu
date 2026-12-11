//! Jaquettes et noms officiels (FR-034, FR-035, research.md R11) : un jeu
//! à la fois, demandé à sa boutique sur un fil à part, et seulement si
//! « Accès à Internet » est actif (FR-036). Ce qui a été obtenu n'est
//! jamais redemandé (SC-008) ; un échec l'est au plus une fois par jour.
//!
//! Les jaquettes vont dans le dossier `covers` des données, nommées par
//! l'identifiant du jeu ; la base n'en garde que le nom de fichier.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};

use tdj_core::model::{GameId, Launcher};
use tdj_net::metadata::{Cover, Endpoints, Fetched};
use tdj_store::{MetadataOutcome, MetadataRequest, Store};

use crate::report;

/// Le dossier des jaquettes, dans le dossier de données.
pub const COVERS_DIR: &str = "covers";

/// Tout est à jour : la base n'est relue qu'au bout de ce délai.
const IDLE_MS: i64 = 10 * 60 * 1000;

/// Demande les métadonnées d'un jeu à sa boutique. Le second argument dit si
/// l'accès à Internet est toujours ouvert : relu avant chaque requête qui
/// suit la première.
pub type Fetch =
    Arc<dyn Fn(&MetadataRequest, &dyn Fn() -> bool) -> Result<Fetched, String> + Send + Sync>;

pub struct Covers {
    dir: PathBuf,
    fetch: Fetch,
    pending: Option<(MetadataRequest, Receiver<Result<Fetched, String>>)>,
    /// Rien à demander avant cette heure, en millisecondes.
    idle_until: i64,
    /// « Accès à Internet », partagé avec la requête en cours (FR-036).
    online: Arc<AtomicBool>,
}

impl Covers {
    /// Retire du dossier les jaquettes que la base ne cite plus : celles des
    /// jeux supprimés depuis.
    pub fn new(store: &Store, dir: PathBuf, fetch: Fetch) -> Covers {
        let covers = Covers {
            dir,
            fetch,
            pending: None,
            idle_until: i64::MIN,
            online: Arc::new(AtomicBool::new(false)),
        };
        covers.sweep(store);
        covers
    }

    /// Les boutiques, par `tdj_net`. Le client n'est créé qu'à la première
    /// requête : coupé, l'accès à Internet ne lit pas même les certificats
    /// du système.
    pub fn shops() -> Fetch {
        let endpoints = Endpoints::from_env();
        let client = OnceLock::new();
        Arc::new(move |request, online| {
            let client = client.get_or_init(tdj_net::Client::new);
            let id = &request.external_id;
            match request.launcher {
                Launcher::Steam => tdj_net::metadata::steam(client, &endpoints, id, online),
                Launcher::Gog => tdj_net::metadata::gog(client, &endpoints, id, online),
                // La base ne demande que ces deux boutiques ; une autre serait
                // retentée demain plutôt que classée pour de bon.
                other => return Err(format!("{} : boutique non interrogée", other.as_str())),
            }
            .map_err(|e| e.to_string())
        })
    }

    /// L'accès à Internet vient de changer : la requête en cours le voit
    /// avant sa requête suivante.
    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
    }

    /// À chaque sondage : range la réponse arrivée, puis, si l'accès à
    /// Internet est ouvert, demande le jeu suivant. Rend `true` si un nom ou
    /// une jaquette vient d'arriver.
    pub fn poll(&mut self, store: &Store, now_ms: i64, online: bool) -> bool {
        self.set_online(online);
        let mut named = false;
        if let Some((request, pending)) = &self.pending {
            match pending.try_recv() {
                Ok(answer) => {
                    let request = request.clone();
                    self.pending = None;
                    named = self.keep(store, &request, answer, now_ms);
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    report("jaquette : requête interrompue");
                }
            }
        }
        // Accès coupé, rien n'est retenu : rouvert, il sert au sondage
        // suivant.
        if online && now_ms >= self.idle_until {
            self.ask_next(store, now_ms);
        }
        named
    }

    fn ask_next(&mut self, store: &Store, now_ms: i64) {
        let next = store
            .next_metadata_request(now_ms)
            .inspect_err(|e| report(format!("jaquette : {e}")))
            .ok()
            .flatten();
        let Some(request) = next else {
            self.idle_until = now_ms.saturating_add(IDLE_MS);
            self.sweep(store);
            return;
        };
        // Noté avant la requête : un agent arrêté pendant qu'elle part ne
        // la refait pas avant un jour. Sans cette note, pas de requête.
        if let Err(e) = store.note_metadata_attempt(request.game, now_ms) {
            report(format!("jaquette : {e}"));
            self.idle_until = now_ms.saturating_add(IDLE_MS);
            return;
        }
        let (answer, pending) = mpsc::channel();
        let (fetch, online) = (Arc::clone(&self.fetch), Arc::clone(&self.online));
        let asked = request.clone();
        std::thread::spawn(move || {
            let _ = answer.send(fetch(&asked, &|| online.load(Ordering::SeqCst)));
        });
        self.pending = Some((request, pending));
    }

    fn keep(
        &self,
        store: &Store,
        request: &MetadataRequest,
        answer: Result<Fetched, String>,
        now_ms: i64,
    ) -> bool {
        let outcome = match answer {
            Ok(Fetched::Unknown) => MetadataOutcome::Unavailable,
            Ok(Fetched::Found(found)) => match self.save_cover(request.game, found.cover) {
                Ok(cover_file) => MetadataOutcome::Fetched {
                    official_name: found.official_name,
                    cover_file,
                },
                // Retenté demain, comme une requête ratée.
                Err(e) => {
                    report(format!("jaquette : {e}"));
                    return false;
                }
            },
            Err(e) => {
                report(format!("jaquette : {e}"));
                return false;
            }
        };
        match store.set_metadata(request.game, &outcome, now_ms) {
            Ok(kept) => {
                if !kept {
                    self.sweep(store);
                }
                kept && matches!(outcome, MetadataOutcome::Fetched { .. })
            }
            Err(e) => {
                report(format!("jaquette : {e}"));
                false
            }
        }
    }

    /// Écrit la jaquette du jeu et rend son nom de fichier.
    fn save_cover(&self, game: GameId, cover: Option<Cover>) -> std::io::Result<Option<String>> {
        let Some(cover) = cover else {
            return Ok(None);
        };
        let name = format!("{}.{}", game.0, cover.format.extension());
        write_atomically(&self.dir, &name, &cover.bytes)?;
        Ok(Some(name))
    }

    /// Retire les fichiers que la base ne cite plus.
    fn sweep(&self, store: &Store) {
        let Ok(kept) = store
            .cover_files()
            .inspect_err(|e| report(format!("jaquette : {e}")))
        else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !kept.iter().any(|file| name == file.as_str()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Écrit `name` dans `dir` d'un coup : un agent arrêté en route laisse au
/// pire un fichier temporaire, que le prochain ménage retire.
fn write_atomically(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let partial = dir.join(format!("{name}.part"));
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, dir.join(name))
}

#[cfg(test)]
mod tests;
