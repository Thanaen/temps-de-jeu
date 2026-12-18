//! Jaquettes et noms officiels (FR-034, FR-035, research.md R11) : un jeu
//! à la fois, sur un fil à part, et seulement si « Accès à Internet » est
//! actif (FR-036), comme le dit l'écran Réglages. Un jeu Steam ou GOG est
//! demandé au relais du projet ; un jeu Lutris ou Heroic prend la jaquette
//! que son launcher a déjà en cache sur la machine. Ce qui a été obtenu
//! n'est jamais redemandé (SC-008) ; un échec l'est au plus une fois par
//! jour. Une source qui ne connaît pas le jeu n'est plus demandée : le jeu
//! l'est aussitôt à sa source suivante (un jeu GOG que le relais ignore
//! prend la jaquette que Heroic a en cache).
//!
//! Les jaquettes vont dans le dossier `covers` des données, nommées par
//! l'identifiant du jeu et l'heure de leur arrivée ; la base n'en garde que
//! le nom de fichier. L'heure rend chaque nom unique : un identifiant repris
//! par un autre jeu (après « Tout effacer ») ne fait pas montrer à
//! l'interface l'image restée dans son cache sous l'ancien nom.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use tdj_core::model::{GameId, Launcher};
use tdj_core::tint::CoverTint;
use tdj_launchers::heroic::Heroic;
use tdj_launchers::lutris::Lutris;
use tdj_net::metadata::{Cover, Fetched, ImageFormat, Metadata, Shop};
use tdj_store::{MetadataOutcome, MetadataRequest, SavedCover, Store};

use crate::report;

mod decode;
mod shrink;
mod tint;

/// Âge sous lequel un fichier temporaire est celui d'une écriture en cours.
const WRITING: Duration = Duration::from_secs(60);

/// Tout est à jour : la base n'est relue qu'au bout de ce délai.
const IDLE_MS: i64 = 10 * 60 * 1000;

/// À qui demander, dans l'ordre : les boutiques passent par le relais,
/// Lutris et Heroic par les fichiers de la machine.
const SOURCES: [Launcher; 4] = [
    Launcher::Steam,
    Launcher::Gog,
    Launcher::Lutris,
    Launcher::Heroic,
];

/// Demande les métadonnées d'un jeu à sa source : le relais, ou le cache
/// d'images de son launcher. Le second argument dit si l'accès à Internet
/// est toujours ouvert : le relais le relit avant chaque requête.
pub type Fetch =
    Arc<dyn Fn(&MetadataRequest, &dyn Fn() -> bool) -> Result<Fetched, String> + Send + Sync>;

pub struct Covers {
    dir: PathBuf,
    fetch: Fetch,
    pending: Option<(MetadataRequest, Receiver<Answer>)>,
    /// Rien à demander avant cette heure, en millisecondes.
    idle_until: i64,
    /// « Accès à Internet », partagé avec la requête en cours (FR-036).
    online: Arc<AtomicBool>,
    /// Teintes des jaquettes d'une version d'avant #115, lues au démarrage
    /// sur un fil à part.
    catch_up: Option<Receiver<(String, Option<CoverTint>)>>,
}

/// La réponse d'une requête et la teinte de sa jaquette, lue sur le fil de
/// la requête (#115).
type Answer = Result<(Fetched, Option<CoverTint>), String>;

impl Covers {
    /// Retire du dossier les jaquettes que la base ne cite plus : celles des
    /// jeux supprimés depuis.
    pub fn new(store: &Store, dir: PathBuf, fetch: Fetch) -> Covers {
        let mut covers = Covers {
            dir,
            fetch,
            pending: None,
            idle_until: i64::MIN,
            online: Arc::new(AtomicBool::new(false)),
            catch_up: None,
        };
        // Jaquettes d'une version d'avant, encore à leur taille d'origine
        // ou sans teinte : réduites une fois, à côté du suivi, puis lues.
        let saved = covers.sweep(store);
        let untinted = store
            .untinted_covers()
            .inspect_err(|e| report(format!("jaquette : {e}")))
            .unwrap_or_default();
        if saved.is_some() || !untinted.is_empty() {
            let (send, tints) = mpsc::channel();
            let dir = covers.dir.clone();
            std::thread::spawn(move || {
                if let Some(saved) = saved {
                    shrink::saved(&dir, &saved);
                }
                for file in untinted {
                    let tint = tint::of_file(&dir.join(&file));
                    if send.send((file, tint)).is_err() {
                        return;
                    }
                }
            });
            covers.catch_up = Some(tints);
        }
        covers
    }

    /// Steam et GOG par le relais de `tdj_net`, Lutris et Heroic par leur
    /// cache d'images.
    pub fn sources() -> Fetch {
        let relay = tdj_net::Relay::new();
        let local = Local {
            lutris: Lutris::system(),
            heroic: Heroic::system(),
        };
        Arc::new(move |request, online| {
            let shop = match request.launcher {
                Launcher::Steam => Shop::Steam,
                Launcher::Gog => Shop::Gog,
                Launcher::Lutris | Launcher::Heroic => return local.cover(request),
                // Seuls ces launchers sont demandés ; un autre serait
                // retenté demain plutôt que classé pour de bon.
                other => return Err(format!("{} : launcher non interrogé", other.as_str())),
            };
            tdj_net::metadata::fetch(&relay, shop, &request.external_id, online)
                .map_err(|e| e.to_string())
        })
    }

    /// L'accès à Internet vient de changer : la requête en cours le voit
    /// avant sa requête suivante.
    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
    }

    /// À chaque sondage : range la réponse arrivée, puis, si l'accès à
    /// Internet est ouvert, demande le jeu suivant. Rend `true` si un nom,
    /// une jaquette ou la teinte d'une jaquette vient d'arriver.
    pub fn poll(&mut self, store: &Store, now_ms: i64, online: bool) -> bool {
        self.set_online(online);
        let mut changed = self.keep_caught_up(store);
        if let Some((request, pending)) = &self.pending {
            match pending.try_recv() {
                Ok(answer) => {
                    let request = request.clone();
                    self.pending = None;
                    changed |= self.keep(store, &request, answer, now_ms);
                }
                Err(TryRecvError::Empty) => return changed,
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
        changed
    }

    /// « Tout effacer » (FR-026) : la réponse attendue est abandonnée, car
    /// l'identifiant de son jeu peut être repris par un autre. Le dossier
    /// perd tout ce que la base ne cite plus, donc tout, et les jeux
    /// détectés ensuite sont demandés sans attendre.
    pub fn wiped(&mut self, store: &Store) {
        self.pending = None;
        self.idle_until = i64::MIN;
        self.sweep(store);
    }

    /// Range les teintes lues au démarrage ; vrai s'il y en a.
    fn keep_caught_up(&mut self, store: &Store) -> bool {
        let Some(tints) = &self.catch_up else {
            return false;
        };
        let mut kept = false;
        loop {
            match tints.try_recv() {
                Ok((file, tint)) => match store.set_cover_tint(&file, tint) {
                    Ok(()) => kept = true,
                    Err(e) => report(format!("jaquette : {e}")),
                },
                Err(TryRecvError::Empty) => return kept,
                Err(TryRecvError::Disconnected) => {
                    self.catch_up = None;
                    return kept;
                }
            }
        }
    }

    fn ask_next(&mut self, store: &Store, now_ms: i64) {
        let next = store
            .next_metadata_request(now_ms, &SOURCES)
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
            let answer_with_tint =
                fetch(&asked, &|| online.load(Ordering::SeqCst)).map(|mut fetched| {
                    // Réduite et lue ici, pas sur le fil du suivi.
                    let mut tint = None;
                    if let Fetched::Found(Metadata {
                        cover: Some(cover), ..
                    }) = &mut fetched
                    {
                        shrink::cover(cover);
                        tint = tint::of_cover(cover);
                    }
                    (fetched, tint)
                });
            let _ = answer.send(answer_with_tint);
        });
        self.pending = Some((request, pending));
    }

    fn keep(&self, store: &Store, request: &MetadataRequest, answer: Answer, now_ms: i64) -> bool {
        let outcome = match answer {
            Ok((Fetched::Unknown, _)) => MetadataOutcome::Unavailable {
                launcher: request.launcher,
                external_id: request.external_id.clone(),
            },
            Ok((Fetched::Found(found), tint)) => {
                match self.save_cover(request.game, found.cover, now_ms) {
                    Ok(file) => MetadataOutcome::Fetched {
                        official_name: found.official_name,
                        cover: file.map(|file| SavedCover { file, tint }),
                    },
                    // Retenté demain, comme une requête ratée.
                    Err(e) => {
                        report(format!("jaquette : {e}"));
                        return false;
                    }
                }
            }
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
    fn save_cover(
        &self,
        game: GameId,
        cover: Option<Cover>,
        now_ms: i64,
    ) -> std::io::Result<Option<String>> {
        let Some(cover) = cover else {
            return Ok(None);
        };
        let name = format!("{}-{now_ms}.{}", game.0, cover.format.extension());
        write_atomically(&self.dir, &name, &cover.bytes)?;
        Ok(Some(name))
    }

    /// Retire les fichiers que la base ne cite plus, et rend ceux qu'elle
    /// cite. Un fichier temporaire récent est celui d'une écriture en cours
    /// (`write_atomically`, peut-être sur le fil de la réduction) : il reste.
    fn sweep(&self, store: &Store) -> Option<Vec<String>> {
        let kept = store
            .cover_files()
            .inspect_err(|e| report(format!("jaquette : {e}")))
            .ok()?;
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Some(kept);
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let writing = name.to_string_lossy().ends_with(".part")
                && entry
                    .metadata()
                    .and_then(|file| file.modified())
                    .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < WRITING));
            if !writing && !kept.iter().any(|file| name == file.as_str()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        Some(kept)
    }
}

/// Au-delà, ce n'est pas une jaquette : la même limite que pour le relais.
const LOCAL_LIMIT: u64 = 8 * 1024 * 1024;

/// Heroic écrit ses images directement à leur place, sans fichier
/// temporaire : un fichier modifié il y a moins longtemps est peut-être
/// encore en cours d'écriture.
const SETTLING: Duration = Duration::from_secs(10);

/// L'image va jusqu'à son marqueur de fin : un téléchargement coupé garde
/// des premiers octets valides mais perd la fin.
fn whole(cover: &Cover) -> bool {
    let bytes = &cover.bytes;
    match cover.format {
        ImageFormat::Jpeg => bytes.ends_with(&[0xFF, 0xD9]),
        ImageFormat::Png => bytes.len() >= 8 && &bytes[bytes.len() - 8..bytes.len() - 4] == b"IEND",
        ImageFormat::WebP => {
            bytes.len() >= 8 && {
                let riff = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                bytes.len() as u64 >= u64::from(riff) + 8
            }
        }
    }
}

/// Les launchers qui gardent leurs jaquettes sur la machine.
struct Local {
    lutris: Lutris,
    heroic: Heroic,
}

impl Local {
    /// La jaquette que Lutris ou Heroic a déjà en cache pour ce jeu, sans
    /// nom officiel : le nom reste celui du launcher. Absente (pas encore
    /// téléchargée par le launcher), trop lourde ou illisible : un échec,
    /// retenté le lendemain.
    fn cover(&self, request: &MetadataRequest) -> Result<Fetched, String> {
        let id = &request.external_id;
        let failed =
            |why: &dyn std::fmt::Display| format!("{} « {id} » : {why}", request.launcher.as_str());
        let path = match request.launcher {
            Launcher::Lutris => self.lutris.cover(id),
            Launcher::Heroic => self.heroic.cover(id),
            _ => None,
        }
        .ok_or_else(|| failed(&"pas de jaquette en cache"))?;
        let file = std::fs::metadata(&path).map_err(|e| failed(&e))?;
        if file.len() > LOCAL_LIMIT {
            return Err(failed(&"jaquette trop lourde"));
        }
        if file
            .modified()
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < SETTLING))
        {
            return Err(failed(&"jaquette en cours de téléchargement"));
        }
        let bytes = std::fs::read(&path).map_err(|e| failed(&e))?;
        let cover = Cover::from_bytes(bytes).ok_or_else(|| failed(&"format inconnu"))?;
        if !whole(&cover) {
            return Err(failed(&"jaquette incomplète"));
        }
        Ok(Fetched::Found(Metadata {
            official_name: None,
            cover: Some(cover),
        }))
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
