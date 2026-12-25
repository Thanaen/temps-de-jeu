//! Données du jour et retours, envoyés au dépôt privé. Une fois par jour,
//! une copie complète de la base, le journal de l'agent et quelques
//! informations sur la machine partent en un seul commit. Chaque retour écrit
//! depuis l'interface (un fichier texte dans `perso/retours`) y devient une
//! issue ; ses captures d'écran partent d'abord dans le dépôt, sous
//! `retours/`, et l'issue les affiche.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tdj_net::perso::{File, Repo};
use tdj_store::Store;
use tdj_store::perso::Waiting;

use super::log;
use crate::report;

/// Heure du dernier envoi réussi des données du jour, en millisecondes.
const SENT_AT_FILE: &str = "donnees-envoyees-le";
const SNAPSHOT_FILE: &str = "base.sqlite3";
/// Branche du dépôt privé qui reçoit les données.
const BRANCH: &str = "main";

const LOOK_EVERY: Duration = Duration::from_secs(60);
/// Après un échec, on attend avant de retenter : un jeton expiré ne doit pas
/// faire une requête par minute.
const AFTER_FAILURE: Duration = Duration::from_secs(15 * 60);
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Ce qu'un envoi doit faire.
#[derive(Debug)]
pub(super) struct Job {
    pub feedback: Vec<Waiting>,
    /// La copie de la base, si les données du jour sont dues.
    pub snapshot: Option<PathBuf>,
    /// Date locale, pour le message du commit.
    pub day: String,
}

/// Ce qu'un envoi a fait.
#[derive(Debug, Default)]
pub(super) struct Sent {
    /// Les retours devenus des issues.
    pub feedback: Vec<Waiting>,
    pub daily: bool,
    pub errors: Vec<String>,
}

pub(super) type SendFn = Arc<dyn Fn(Job) -> Sent + Send + Sync>;

pub(super) struct Reports {
    dir: PathBuf,
    send: SendFn,
    next: Instant,
    sent_at: Option<i64>,
    pending: Option<Receiver<Sent>>,
}

impl Reports {
    /// `dir` : le dossier du build perso.
    pub fn new(dir: PathBuf, send: SendFn) -> Reports {
        let sent_at = std::fs::read_to_string(dir.join(SENT_AT_FILE))
            .ok()
            .and_then(|text| text.trim().parse().ok());
        Reports {
            dir,
            send,
            next: Instant::now(),
            sent_at,
            pending: None,
        }
    }

    /// À chaque sondage : range le résultat de l'envoi en cours, ou, au plus
    /// une fois par minute, lance celui des retours en attente et des
    /// données du jour si elles sont dues.
    pub fn poll(&mut self, store: &Store, online: bool, now: Instant, wall: Timestamp) {
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(sent) => {
                    self.pending = None;
                    self.keep(sent, now, wall);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    report("build perso : envoi interrompu");
                }
            }
            return;
        }
        if !online || now < self.next {
            return;
        }
        self.next = now + LOOK_EVERY;
        let feedback = tdj_store::perso::waiting_feedback(&self.dir);
        // Un dernier envoi dans le futur vient d'une horloge alors en avance :
        // il ne compte pas, sinon rien ne partirait avant cette date.
        let due = self
            .sent_at
            .is_none_or(|at| !(0..DAY_MS).contains(&(wall.as_millisecond() - at)));
        // La copie se fait dans le fil d'envoi, par une connexion à elle :
        // sur une grosse base, elle prendrait plus que l'intervalle de
        // sondage et l'agent y verrait une mise en veille.
        let database = if due {
            store.connection().path().map(PathBuf::from)
        } else {
            None
        };
        if feedback.is_empty() && database.is_none() {
            return;
        }
        let day = TimeZone::system().to_datetime(wall).date().to_string();
        let dir = self.dir.clone();
        let send = Arc::clone(&self.send);
        let (answer, pending) = mpsc::channel();
        std::thread::spawn(move || {
            let mut errors = Vec::new();
            let snapshot = database.and_then(|database| {
                snapshot(&database, &dir)
                    .inspect_err(|e| errors.push(format!("copie de la base : {e}")))
                    .ok()
            });
            let mut sent = if feedback.is_empty() && snapshot.is_none() {
                Sent::default()
            } else {
                send(Job {
                    feedback,
                    snapshot,
                    day,
                })
            };
            sent.errors.extend(errors);
            let _ = answer.send(sent);
        });
        self.pending = Some(pending);
    }

    fn keep(&mut self, sent: Sent, now: Instant, wall: Timestamp) {
        for feedback in &sent.feedback {
            let _ = feedback.remove();
        }
        if !sent.feedback.is_empty() {
            log(&format_args!("{} retour(s) envoyé(s)", sent.feedback.len()));
        }
        if sent.daily {
            log(&"données du jour envoyées");
            let at = wall.as_millisecond();
            self.sent_at = Some(at);
            let _ = std::fs::write(self.dir.join(SENT_AT_FILE), at.to_string());
        }
        if !sent.errors.is_empty() {
            self.next = now + AFTER_FAILURE;
        }
        for e in sent.errors {
            report(format!("build perso : {e}"));
        }
    }
}

/// Copie cohérente de la base, faite par SQLite pendant que l'agent écrit
/// (journal WAL : la lecture ne le bloque pas).
fn snapshot(database: &Path, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(SNAPSHOT_FILE);
    let _ = std::fs::remove_file(&path);
    let target = path.to_str().ok_or("chemin illisible")?;
    tdj_store::ReadStore::open(database)
        .map_err(|e| e.to_string())?
        .connection()
        .execute("VACUUM INTO ?1", [target])
        .map_err(|e| e.to_string())?;
    Ok(path)
}

/// Titre d'une issue : la première ligne du retour, raccourcie.
fn title(text: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Retour");
    let mut title: String = first.chars().take(72).collect();
    if first.chars().count() > 72 {
        title.push('…');
    }
    title
}

/// L'envoi au dépôt privé, par `tdj_net`. `online` : « Accès à Internet »,
/// relu avant chaque envoi (FR-036).
pub(super) fn github(repo: Repo, build: u64, dir: PathBuf, online: Arc<AtomicBool>) -> SendFn {
    let client = tdj_net::Client::new();
    Arc::new(move |job| {
        let mut sent = Sent::default();
        let cut = || !online.load(Ordering::Relaxed);
        for feedback in job.feedback {
            if cut() {
                break;
            }
            let text = match feedback.text() {
                Ok(text) => text,
                Err(e) => {
                    sent.errors
                        .push(format!("retour {} : {e}", feedback.name()));
                    continue;
                }
            };
            let images = match send_images(&client, &repo, &feedback) {
                Ok(images) => images,
                Err(e) => {
                    sent.errors.push(format!("captures d'un retour : {e}"));
                    continue;
                }
            };
            let body = format!("{text}{images}\n\n---\nBuild perso {build}");
            match tdj_net::perso::open_issue(&client, &repo, &title(&text), &body) {
                Ok(()) => sent.feedback.push(feedback),
                Err(e) => sent.errors.push(format!("envoi d'un retour : {e}")),
            }
        }
        if let Some(snapshot) = job.snapshot {
            // Coupé en route : les données partiront au prochain essai.
            if !cut() {
                let message = format!("Données du {}", job.day);
                match daily_files(&snapshot, &dir, build).and_then(|files| {
                    tdj_net::perso::commit_files(&client, &repo, BRANCH, &message, &files)
                        .map_err(|e| e.to_string())
                }) {
                    Ok(()) => sent.daily = true,
                    Err(e) => sent.errors.push(format!("données du jour : {e}")),
                }
            }
            let _ = std::fs::remove_file(&snapshot);
        }
        sent
    })
}

/// Écrit les images du retour dans le dépôt, en un commit, sous
/// `retours/<heure du retour>/`, sauf si un essai précédent l'a déjà fait,
/// et rend le Markdown qui les affiche dans l'issue (vide sans image).
fn send_images(
    client: &tdj_net::Client,
    repo: &Repo,
    feedback: &Waiting,
) -> Result<String, String> {
    let images = feedback.images();
    if images.is_empty() {
        return Ok(String::new());
    }
    let paths: Vec<String> = images
        .iter()
        .map(|image| {
            let name = image.file_name().unwrap_or_default().to_string_lossy();
            format!("retours/{}/{name}", feedback.name())
        })
        .collect();
    if !feedback.images_sent() {
        let mut files = Vec::with_capacity(images.len());
        for (image, path) in images.iter().zip(&paths) {
            files.push(File {
                path: path.clone(),
                bytes: std::fs::read(image).map_err(|e| format!("{}: {e}", image.display()))?,
            });
        }
        let message = format!("Captures du retour {}", feedback.name());
        tdj_net::perso::commit_files(client, repo, BRANCH, &message, &files)
            .map_err(|e| e.to_string())?;
        // Sans la marque, un nouvel essai renverrait les mêmes images : rien
        // de faux, seulement un commit de plus.
        let _ = feedback.mark_images_sent();
    }
    Ok(images_markdown(repo, &paths))
}

/// Une image par ligne, sous le texte du retour.
fn images_markdown(repo: &Repo, paths: &[String]) -> String {
    let mut markdown = String::from("\n");
    for (n, path) in paths.iter().enumerate() {
        let n = n + 1;
        match repo.raw_link(BRANCH, path) {
            Some(link) => markdown.push_str(&format!("\n![Capture {n}]({link})")),
            None => markdown.push_str(&format!("\nCapture {n} : `{path}`")),
        }
    }
    markdown
}

/// La copie de la base, le journal et les informations sur la machine.
fn daily_files(snapshot: &Path, dir: &Path, build: u64) -> Result<Vec<File>, String> {
    let mut files = vec![File {
        path: format!("donnees/{SNAPSHOT_FILE}"),
        bytes: std::fs::read(snapshot).map_err(|e| e.to_string())?,
    }];
    for log in super::channel::log_files(dir) {
        if let (Ok(bytes), Some(name)) = (std::fs::read(&log), log.file_name()) {
            files.push(File {
                path: format!("donnees/{}", name.to_string_lossy()),
                bytes,
            });
        }
    }
    let infos = serde_json::json!({
        "build": build,
        "version": tdj_core::VERSION,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "envoye_le": Timestamp::now().to_string(),
    });
    files.push(File {
        path: "donnees/infos.json".to_owned(),
        bytes: serde_json::to_vec_pretty(&infos).map_err(|e| e.to_string())?,
    });
    Ok(files)
}

#[cfg(test)]
mod tests;
