//! Mise à jour de l'app installée (FR-038, research.md R15). Une fois une
//! version plus récente vue par `update.rs`, l'agent télécharge ses paquets
//! sur un fil à part, puis Velopack les installe : dès que personne ne se sert
//! de l'app, ou au clic dans la fenêtre. Velopack attend l'arrêt de l'agent,
//! remplace l'app et la relance.
//!
//! Hors d'une copie posée par `Setup.exe` ou d'une AppImage (`cargo run`,
//! build perso), [`Installer::of_this_app`] ne rend rien : la nouvelle version
//! est seulement signalée.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use tdj_net::releases::Releases;
use tdj_platform::spawn::AGENT_ARG;
use velopack::bundle::Manifest;
use velopack::sources::UpdateSource;
use velopack::{UpdateCheck, UpdateManager, VelopackApp, VelopackAsset, VelopackAssetFeed};

use crate::report;

/// Un téléchargement raté est retenté après ce délai.
const RETRY: Duration = Duration::from_secs(24 * 60 * 60);
/// Sans jeu ni fenêtre pendant ce temps, l'app n'est pas utilisée. Laisse
/// aussi à l'interface qui vient de lancer l'agent le temps de s'y connecter.
const QUIET: Duration = Duration::from_secs(60);

/// Ce que Velopack relance une fois la version installée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    /// Le suivi seul, comme à l'ouverture de session.
    Agent,
    /// La fenêtre, qui relance le suivi.
    Window,
}

/// Télécharge la dernière version et rend son numéro ; `None` si la liste
/// des paquets n'en a pas de plus récente que l'app.
type Fetch = Arc<dyn Fn() -> Result<Option<String>, String> + Send + Sync>;
/// Lance l'installation de la version téléchargée, que l'arrêt de l'agent
/// laisse faire.
type Apply = Box<dyn Fn(&str, Restart) -> Result<(), String>>;

pub struct Installer {
    fetch: Fetch,
    apply: Apply,
    /// « Accès à Internet », relu avant chaque requête (FR-036).
    online: Arc<AtomicBool>,
    pending: Option<Receiver<Result<Option<String>, String>>>,
    /// La dernière version demandée, et quand.
    asked: Option<(String, Instant)>,
    /// La version téléchargée.
    ready: Option<String>,
    quiet_since: Option<Instant>,
}

impl Installer {
    /// `None` si Velopack n'a pas installé l'exécutable en marche.
    pub fn of_this_app() -> Option<Installer> {
        let online = Arc::new(AtomicBool::new(false));
        let feed = Feed {
            releases: Releases::new(),
            online: Arc::clone(&online),
        };
        #[cfg(target_os = "linux")]
        let locator = Some(own_packages()?);
        #[cfg(not(target_os = "linux"))]
        let locator = None;
        let manager = UpdateManager::new(feed, None, locator).ok()?;
        let ready = manager
            .get_update_pending_restart()
            .map(|package| package.Version);
        let fetch = {
            let manager = manager.clone();
            Arc::new(move || fetch(&manager).map_err(|e| e.to_string()))
        };
        let apply = Box::new(move |version: &str, restart| {
            // Velopack garde en silence un paquet qu'il n'a pas pu effacer :
            // celui d'une version retirée resterait le plus récent.
            let package = manager
                .get_update_pending_restart()
                .filter(|package| package.Version == version)
                .ok_or("paquet téléchargé introuvable")?;
            let args = match restart {
                Restart::Agent => &[AGENT_ARG][..],
                Restart::Window => &[],
            };
            manager
                .wait_exit_then_apply_updates(&package, true, true, args)
                .map_err(|e| e.to_string())
        });
        Some(Installer::new(fetch, apply, online, ready))
    }

    fn new(
        fetch: Fetch,
        apply: Apply,
        online: Arc<AtomicBool>,
        ready: Option<String>,
    ) -> Installer {
        Installer {
            fetch,
            apply,
            online,
            pending: None,
            asked: None,
            ready,
            quiet_since: None,
        }
    }

    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::Relaxed);
    }

    /// À chaque sondage : range la version arrivée, ou va chercher
    /// `available`, la version plus récente que l'app, si l'accès à Internet
    /// le permet. Rend `true` quand une version vient d'arriver.
    pub fn poll(&mut self, available: Option<&str>, now: Instant) -> bool {
        if let Some(pending) = &self.pending {
            let answer = match pending.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Err("interrompu".to_owned()),
            };
            self.pending = None;
            return match answer {
                Ok(Some(version)) => {
                    self.ready = Some(version);
                    true
                }
                Ok(None) => false,
                Err(e) => {
                    report(format!("téléchargement de la mise à jour : {e}"));
                    // Coupé par la personne, il reprend dès l'accès rétabli.
                    if !self.online.load(Ordering::Relaxed) {
                        self.asked = None;
                    }
                    false
                }
            };
        }
        let Some(available) = available.filter(|_| self.online.load(Ordering::Relaxed)) else {
            return false;
        };
        let asked = self
            .asked
            .as_ref()
            .is_some_and(|(version, at)| version == available && now.duration_since(*at) < RETRY);
        if asked || self.ready.as_deref() == Some(available) {
            return false;
        }
        self.asked = Some((available.to_owned(), now));
        let fetch = Arc::clone(&self.fetch);
        let (answer, pending) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = answer.send(fetch());
        });
        self.pending = Some(pending);
        false
    }

    /// `version` est prête à s'installer. Aucune ne l'est pendant un
    /// téléchargement, qui remplace le paquet posé.
    pub fn ready(&self, version: &str) -> bool {
        self.pending.is_none() && self.ready.as_deref() == Some(version)
    }

    /// `unused` : ni session de jeu, ni fenêtre. Rend `true` quand cela dure
    /// depuis assez longtemps pour installer sans gêner personne.
    pub fn quiet(&mut self, unused: bool, now: Instant) -> bool {
        if !unused {
            self.quiet_since = None;
            return false;
        }
        now.duration_since(*self.quiet_since.get_or_insert(now)) >= QUIET
    }

    /// Lance l'installation de `version` ; l'agent doit ensuite s'arrêter.
    pub fn apply(&self, version: &str, restart: Restart) -> Result<(), String> {
        (self.apply)(version, restart)
    }
}

fn fetch(manager: &UpdateManager) -> Result<Option<String>, velopack::Error> {
    let UpdateCheck::UpdateAvailable(update) = manager.check_for_updates()? else {
        return Ok(None);
    };
    manager.download_updates(&update, None)?;
    Ok(Some(update.TargetFullRelease.Version))
}

/// Les paquets publiés, lus par `tdj_net`. La source HTTP de Velopack
/// enverrait un identifiant de l'installation à chaque lecture (FR-038).
struct Feed {
    releases: Releases,
    online: Arc<AtomicBool>,
}

impl Feed {
    fn check_online(&self) -> Result<(), velopack::Error> {
        if self.online.load(Ordering::Relaxed) {
            Ok(())
        } else {
            Err(other(tdj_net::Error::Cut))
        }
    }
}

fn other(e: tdj_net::Error) -> velopack::Error {
    velopack::Error::Other(e.to_string())
}

impl UpdateSource for Feed {
    fn get_release_feed(
        &self,
        channel: &str,
        app: &Manifest,
        _staged_user_id: &str,
    ) -> Result<VelopackAssetFeed, velopack::Error> {
        self.check_online()?;
        let mut feed: VelopackAssetFeed =
            serde_json::from_str(&self.releases.feed(channel).map_err(other)?)?;
        // Velopack ne compare pas les identifiants : une copie d'essai
        // (`RELEASE_PACK_ID`) deviendrait la vraie app.
        feed.Assets.retain(|asset| asset.PackageId == app.id);
        Ok(feed)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        local_file: &Path,
        _progress: Option<Sender<i16>>,
    ) -> Result<(), velopack::Error> {
        self.check_online()?;
        self.releases
            .download(&asset.FileName, local_file, &self.online)
            .map_err(other)
    }
}

/// L'AppImage en marche, avec ses paquets dans le dossier de données. Velopack
/// les met d'office dans `/var/tmp/velopack`, où un autre compte de la machine
/// pourrait déposer le sien. `None` hors d'une AppImage.
#[cfg(target_os = "linux")]
fn own_packages() -> Option<velopack::locator::VelopackLocatorConfig> {
    use velopack::locator::{LocationContext, VelopackLocatorConfig, auto_locate_app_manifest};

    let app = auto_locate_app_manifest(LocationContext::FromCurrentExe).ok()?;
    let bin = app.get_current_bin_dir();
    Some(VelopackLocatorConfig {
        RootAppDir: app.get_appimage_path(),
        UpdateExePath: app.get_update_path(),
        PackagesDir: tdj_store::data_dir().ok()?.join("updates"),
        ManifestPath: bin.join("sq.version"),
        CurrentBinaryDir: bin,
        IsPortable: app.get_is_portable(),
    })
}

/// Les étapes de Velopack, au tout début de `main`. Quand le désinstalleur
/// lance l'app, elle retire son démarrage automatique et s'arrête là.
/// L'historique reste. L'installation d'une version téléchargée est à
/// l'agent seul : Velopack la ferait ici à tout lancement, partie en cours
/// comprise.
pub fn run_hooks() {
    let hooks = VelopackApp::build().set_auto_apply_on_startup(false);
    #[cfg(target_os = "linux")]
    let hooks = match own_packages() {
        Some(locator) => hooks.set_locator(locator),
        None => return,
    };
    #[cfg(windows)]
    let hooks = hooks.on_before_uninstall_fast_callback(|_| crate::system::forget_autostart());
    let mut hooks = hooks;
    hooks.run();
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    struct Fake {
        installer: Installer,
        fetched: Arc<Mutex<u32>>,
    }

    fn fake(answer: Result<Option<String>, String>) -> Fake {
        let fetched = Arc::new(Mutex::new(0));
        let count = Arc::clone(&fetched);
        let fetch: Fetch = Arc::new(move || {
            *count.lock().unwrap() += 1;
            answer.clone()
        });
        let online = Arc::new(AtomicBool::new(true));
        Fake {
            installer: Installer::new(fetch, Box::new(|_, _| Ok(())), online, None),
            fetched,
        }
    }

    fn settle(installer: &mut Installer, available: &str, now: Instant) -> bool {
        let mut arrived = installer.poll(Some(available), now);
        let start = Instant::now();
        while installer.pending.is_some() {
            assert!(start.elapsed() < Duration::from_secs(5), "pas de réponse");
            assert!(!installer.ready(available));
            std::thread::sleep(Duration::from_millis(5));
            arrived = installer.poll(Some(available), now);
        }
        arrived
    }

    #[test]
    fn a_new_release_is_downloaded_once() {
        let mut fake = fake(Ok(Some("0.2.0".into())));
        let now = Instant::now();
        assert!(!fake.installer.poll(None, now));
        assert_eq!(*fake.fetched.lock().unwrap(), 0);
        assert!(settle(&mut fake.installer, "0.2.0", now));
        assert!(fake.installer.ready("0.2.0"));
        // Le paquet posé n'est pas celui d'une autre version annoncée.
        assert!(!fake.installer.ready("0.3.0"));
        settle(&mut fake.installer, "0.2.0", now + 2 * RETRY);
        assert_eq!(*fake.fetched.lock().unwrap(), 1);
        // Une version sortie depuis remplace celle qui attend.
        settle(&mut fake.installer, "0.3.0", now);
        assert_eq!(*fake.fetched.lock().unwrap(), 2);
    }

    #[test]
    fn a_failed_download_waits_a_day() {
        let mut fake = fake(Err("hors ligne".into()));
        let now = Instant::now();
        assert!(!settle(&mut fake.installer, "0.2.0", now));
        settle(&mut fake.installer, "0.2.0", now + RETRY / 2);
        assert_eq!(*fake.fetched.lock().unwrap(), 1);
        settle(&mut fake.installer, "0.2.0", now + RETRY);
        assert_eq!(*fake.fetched.lock().unwrap(), 2);
        assert!(!fake.installer.ready("0.2.0"));
    }

    /// FR-036.
    #[test]
    fn internet_access_off_downloads_nothing() {
        let mut fake = fake(Ok(Some("0.2.0".into())));
        fake.installer.set_online(false);
        settle(&mut fake.installer, "0.2.0", Instant::now());
        assert_eq!(*fake.fetched.lock().unwrap(), 0);
    }

    #[test]
    fn a_download_cut_by_the_user_resumes_with_internet_access() {
        let mut fake = fake(Err("accès à Internet coupé".into()));
        let now = Instant::now();
        fake.installer.poll(Some("0.2.0"), now);
        fake.installer.set_online(false);
        settle(&mut fake.installer, "0.2.0", now);
        assert_eq!(*fake.fetched.lock().unwrap(), 1);
        fake.installer.set_online(true);
        settle(&mut fake.installer, "0.2.0", now);
        assert_eq!(*fake.fetched.lock().unwrap(), 2);
    }

    #[test]
    fn the_app_must_stay_unused_for_a_minute() {
        let mut installer = fake(Ok(None)).installer;
        let now = Instant::now();
        assert!(!installer.quiet(true, now));
        assert!(!installer.quiet(true, now + QUIET / 2));
        // Une fenêtre ouverte ou une partie : le compte repart de zéro.
        assert!(!installer.quiet(false, now + QUIET));
        assert!(!installer.quiet(true, now + QUIET));
        assert!(installer.quiet(true, now + 2 * QUIET));
    }

    /// `cargo test` n'est pas une copie installée.
    #[test]
    fn a_development_build_installs_nothing() {
        assert!(Installer::of_this_app().is_none());
    }
}
