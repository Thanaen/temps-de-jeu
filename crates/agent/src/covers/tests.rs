use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tdj_core::identity::Title;
use tdj_core::model::SourceKind;

use super::*;

const DAY_MS: i64 = tdj_store::RETRY_AFTER_MS;
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];

/// Une fausse boutique : rend `answer` et note ce qu'on lui demande.
struct Fake {
    asked: Arc<Mutex<Vec<(Launcher, String)>>>,
    fetch: Fetch,
}

fn fake(answer: Result<Fetched, String>) -> Fake {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let fetch: Fetch = Arc::new(move |request: &MetadataRequest, _: &dyn Fn() -> bool| {
        seen.lock()
            .unwrap()
            .push((request.launcher, request.external_id.clone()));
        answer.clone()
    });
    Fake { asked, fetch }
}

fn found(name: &str, cover: bool) -> Result<Fetched, String> {
    Ok(Fetched::Found(Metadata {
        official_name: Some(name.into()),
        cover: cover.then(|| Cover {
            bytes: JPEG.to_vec(),
            format: ImageFormat::Jpeg,
        }),
    }))
}

struct Setup {
    dir: tempfile::TempDir,
    store: Store,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("tdj.db")).unwrap();
        Setup { dir, store }
    }

    fn covers_dir(&self) -> PathBuf {
        self.dir.path().join("covers")
    }

    fn covers(&self, fake: &Fake) -> Covers {
        Covers::new(&self.store, self.covers_dir(), Arc::clone(&fake.fetch))
    }

    fn game(&mut self, name: &str, launcher: Launcher, id: &str) -> GameId {
        self.store
            .game_for_title(
                &Title {
                    name: name.into(),
                    source: SourceKind::Launcher(launcher),
                    external_id: id.into(),
                },
                0,
            )
            .unwrap()
    }

    fn files(&self) -> Vec<String> {
        let mut files: Vec<String> = std::fs::read_dir(self.covers_dir())
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        files
    }

    fn name(&self, game: GameId) -> String {
        self.store.game_name(game).unwrap().unwrap().name
    }
}

/// Sonde jusqu'à ce que la réponse soit rangée ; rend ce que dit le
/// dernier sondage.
fn settle(covers: &mut Covers, store: &Store, now_ms: i64) -> bool {
    let online = store.internet_access().unwrap();
    let mut named = covers.poll(store, now_ms, online);
    let start = Instant::now();
    while covers.pending.is_some() {
        assert!(start.elapsed() < Duration::from_secs(5), "pas de réponse");
        std::thread::sleep(Duration::from_millis(5));
        named = covers.poll(store, now_ms, online);
    }
    named
}

#[test]
fn a_steam_game_gets_its_name_and_cover_once() {
    let mut setup = Setup::new();
    let hades = setup.game("hades.exe", Launcher::Steam, "1145360");
    let fake = fake(found("Hades", true));
    let mut covers = setup.covers(&fake);
    assert!(settle(&mut covers, &setup.store, 1_000));
    assert_eq!(setup.name(hades), "Hades");
    let file = format!("{}-1000.jpg", hades.0);
    assert_eq!(setup.files(), std::slice::from_ref(&file));
    assert_eq!(std::fs::read(setup.covers_dir().join(&file)).unwrap(), JPEG);
    // SC-008 : jamais redemandé, même après un redémarrage, des jours plus
    // tard.
    let mut restarted = setup.covers(&fake);
    assert!(!settle(&mut restarted, &setup.store, 30 * DAY_MS));
    assert_eq!(
        *fake.asked.lock().unwrap(),
        [(Launcher::Steam, "1145360".to_owned())]
    );
    assert_eq!(setup.files(), [file]);
}

#[test]
fn nothing_leaves_when_internet_access_is_off() {
    let mut setup = Setup::new();
    setup.game("Hades", Launcher::Steam, "1145360");
    setup.store.set_internet_access(false).unwrap();
    let fake = fake(found("Hades", true));
    let mut covers = setup.covers(&fake);
    for minute in 0..30 {
        settle(&mut covers, &setup.store, minute * 60_000);
    }
    assert!(fake.asked.lock().unwrap().is_empty());
    // Rallumé : dès le sondage suivant.
    setup.store.set_internet_access(true).unwrap();
    settle(&mut covers, &setup.store, 40 * 60_000);
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
}

#[test]
fn turning_internet_access_back_on_asks_at_the_next_poll() {
    let mut setup = Setup::new();
    setup.game("Hades", Launcher::Steam, "1145360");
    setup.store.set_internet_access(false).unwrap();
    let fake = fake(found("Hades", true));
    let mut covers = setup.covers(&fake);
    settle(&mut covers, &setup.store, 0);
    setup.store.set_internet_access(true).unwrap();
    settle(&mut covers, &setup.store, 60_000);
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
}

/// FR-036 : coupé pendant qu'une demande est en route, la requête suivante
/// de cette demande (l'image) le voit.
#[test]
fn a_request_under_way_sees_internet_access_cut() {
    let mut setup = Setup::new();
    setup.game("Hades", Launcher::Steam, "1145360");
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let seen = Arc::new(Mutex::new(None));
    let saw = Arc::clone(&seen);
    let fetch: Fetch = Arc::new(move |_: &MetadataRequest, online: &dyn Fn() -> bool| {
        gate.lock().unwrap().recv().unwrap();
        *saw.lock().unwrap() = Some(online());
        Err("coupé".into())
    });
    let mut covers = Covers::new(&setup.store, setup.covers_dir(), fetch);
    covers.poll(&setup.store, 0, true);
    assert!(covers.pending.is_some());
    setup.store.set_internet_access(false).unwrap();
    covers.set_online(false);
    release.send(()).unwrap();
    settle(&mut covers, &setup.store, 0);
    assert_eq!(*seen.lock().unwrap(), Some(false));
}

#[test]
fn a_failure_is_retried_the_next_day_only() {
    let mut setup = Setup::new();
    let hades = setup.game("hades.exe", Launcher::Steam, "1145360");
    let fake = fake(Err("délai dépassé".into()));
    let mut covers = setup.covers(&fake);
    assert!(!settle(&mut covers, &setup.store, 0));
    for hour in 1..24 {
        settle(&mut covers, &setup.store, hour * 3_600_000);
    }
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
    settle(&mut covers, &setup.store, DAY_MS + 3_600_000);
    assert_eq!(fake.asked.lock().unwrap().len(), 2);
    assert_eq!(setup.name(hades), "hades.exe");
    assert!(setup.files().is_empty());
}

#[test]
fn a_game_the_shop_does_not_know_is_never_asked_again() {
    let mut setup = Setup::new();
    setup.game("Brume", Launcher::Gog, "42");
    let fake = fake(Ok(Fetched::Unknown));
    let mut covers = setup.covers(&fake);
    assert!(!settle(&mut covers, &setup.store, 0));
    settle(&mut covers, &setup.store, 10 * DAY_MS);
    assert_eq!(
        *fake.asked.lock().unwrap(),
        [(Launcher::Gog, "42".to_owned())]
    );
}

#[test]
fn games_are_asked_one_after_the_other() {
    let mut setup = Setup::new();
    let a = setup.game("a", Launcher::Steam, "1");
    let b = setup.game("b", Launcher::Gog, "2");
    let asked = Arc::new(Mutex::new(0));
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let (count, waiting) = (Arc::clone(&asked), Arc::clone(&gate));
    let fetch: Fetch = Arc::new(move |_: &MetadataRequest, _: &dyn Fn() -> bool| {
        *count.lock().unwrap() += 1;
        drop(waiting.lock().unwrap());
        found("Nom", false)
    });
    let mut covers = Covers::new(&setup.store, setup.covers_dir(), fetch);
    // Tant que la première réponse n'est pas là, rien d'autre ne part.
    for second in 0..20 {
        covers.poll(&setup.store, second * 1_000, true);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(*asked.lock().unwrap(), 1);
    drop(held);
    settle(&mut covers, &setup.store, 30_000);
    assert_eq!(*asked.lock().unwrap(), 2);
    assert_eq!((setup.name(a), setup.name(b)), ("Nom".into(), "Nom".into()));
    assert!(setup.files().is_empty());
}

#[test]
fn covers_of_deleted_games_are_removed() {
    let mut setup = Setup::new();
    let hades = setup.game("Hades", Launcher::Steam, "1");
    let celeste = setup.game("Celeste", Launcher::Steam, "2");
    let fake = fake(found("Nom", true));
    let mut covers = setup.covers(&fake);
    settle(&mut covers, &setup.store, 0);
    settle(&mut covers, &setup.store, 0);
    assert_eq!(
        setup.files(),
        [format!("{}-0.jpg", hades.0), format!("{}-0.jpg", celeste.0)]
    );
    // Le reste d'une écriture interrompue part ; une écriture en cours reste.
    let stale = setup.covers_dir().join("9.jpg.part");
    std::fs::write(&stale, b"coupe").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - 2 * WRITING)
        .unwrap();
    std::fs::write(setup.covers_dir().join("8.jpg.part"), b"en cours").unwrap();
    setup
        .store
        .connection()
        .execute("DELETE FROM game WHERE id = ?1", [hades.0])
        .unwrap();
    setup.covers(&fake);
    assert_eq!(
        setup.files(),
        [format!("{}-0.jpg", celeste.0), "8.jpg.part".to_owned()]
    );
}

#[test]
fn a_game_deleted_during_the_request_leaves_no_file() {
    let mut setup = Setup::new();
    let hades = setup.game("Hades", Launcher::Steam, "1");
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let waiting = Arc::clone(&gate);
    let fetch: Fetch = Arc::new(move |_: &MetadataRequest, _: &dyn Fn() -> bool| {
        drop(waiting.lock().unwrap());
        found("Hades", true)
    });
    let mut covers = Covers::new(&setup.store, setup.covers_dir(), fetch);
    assert!(!covers.poll(&setup.store, 0, true));
    setup
        .store
        .connection()
        .execute("DELETE FROM game WHERE id = ?1", [hades.0])
        .unwrap();
    drop(held);
    assert!(!settle(&mut covers, &setup.store, 0));
    assert!(setup.files().is_empty());
}

/// « Tout effacer » (FR-026) : les jaquettes partent, et la réponse attendue
/// pour un jeu effacé ne va pas au jeu qui reprend son identifiant.
#[test]
fn a_wipe_removes_every_cover_and_drops_the_answer_under_way() {
    let mut setup = Setup::new();
    let hades = setup.game("Hades", Launcher::Steam, "1");
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let waiting = Arc::clone(&gate);
    let fetch: Fetch = Arc::new(move |request: &MetadataRequest, _: &dyn Fn() -> bool| {
        drop(waiting.lock().unwrap());
        found(&format!("Nom {}", request.external_id), true)
    });
    let mut covers = Covers::new(&setup.store, setup.covers_dir(), fetch);
    assert!(!covers.poll(&setup.store, 0, true));
    std::fs::create_dir_all(setup.covers_dir()).unwrap();
    std::fs::write(setup.covers_dir().join(format!("{}-0.jpg", hades.0)), JPEG).unwrap();

    setup.store.wipe_all().unwrap();
    covers.wiped(&setup.store);
    assert!(setup.files().is_empty());

    let brume = setup.game("Brume", Launcher::Steam, "3");
    assert_eq!(brume, hades, "l'identifiant est repris");
    drop(held);
    assert!(settle(&mut covers, &setup.store, 0));
    assert_eq!(setup.name(brume), "Nom 3");
    assert_eq!(setup.files(), [format!("{}-0.jpg", brume.0)]);
}

/// Lutris et Heroic : la jaquette vient de leur cache sur la machine, après
/// les jeux des boutiques ; accès coupé, comme pour elles, rien n'est pris.
#[test]
fn lutris_and_heroic_games_are_asked_too_but_not_with_access_off() {
    let mut setup = Setup::new();
    let brume = setup.game("Brume", Launcher::Heroic, "Brume");
    setup.store.set_internet_access(false).unwrap();
    let fake = fake(found("Brume", true));
    let mut covers = setup.covers(&fake);
    settle(&mut covers, &setup.store, 0);
    assert!(fake.asked.lock().unwrap().is_empty());
    setup.store.set_internet_access(true).unwrap();
    assert!(settle(&mut covers, &setup.store, 1_000));
    assert_eq!(
        *fake.asked.lock().unwrap(),
        [(Launcher::Heroic, "Brume".to_owned())]
    );
    assert_eq!(setup.files(), [format!("{}-1000.jpg", brume.0)]);
}

/// La vraie lecture des caches : la jaquette de Lutris est prise telle
/// quelle, sans nom officiel ; une absente ou trop lourde est un échec.
#[test]
fn the_local_cover_is_read_from_the_launcher_cache() {
    let dir = tempfile::tempdir().unwrap();
    let coverart = dir.path().join("coverart");
    std::fs::create_dir_all(&coverart).unwrap();
    let whole_jpeg = [JPEG, &[0xFF, 0xD9]].concat();
    let settled = |name: &str, bytes: &[u8]| {
        let path = coverart.join(name);
        std::fs::write(&path, bytes).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::SystemTime::now() - 2 * SETTLING)
            .unwrap();
    };
    settled("brume.jpg", &whole_jpeg);
    settled("lourd.jpg", &vec![0xFF; LOCAL_LIMIT as usize + 1]);
    settled("coupe.jpg", JPEG);
    std::fs::write(coverart.join("frais.jpg"), &whole_jpeg).unwrap();
    let local = Local {
        lutris: Lutris::new(vec![tdj_launchers::lutris::Install {
            database: dir.path().join("pga.db"),
            game_configs: Vec::new(),
        }]),
        heroic: Heroic::new(Vec::new()),
    };
    let ask = |launcher, id: &str| {
        local.cover(&MetadataRequest {
            game: GameId(1),
            launcher,
            external_id: id.into(),
        })
    };
    assert_eq!(
        ask(Launcher::Lutris, "brume"),
        Ok(Fetched::Found(Metadata {
            official_name: None,
            cover: Some(Cover {
                bytes: whole_jpeg.clone(),
                format: ImageFormat::Jpeg,
            }),
        }))
    );
    assert!(ask(Launcher::Lutris, "lourd").is_err());
    assert!(
        ask(Launcher::Lutris, "coupe").is_err(),
        "téléchargement coupé"
    );
    assert!(
        ask(Launcher::Lutris, "frais").is_err(),
        "encore en écriture"
    );
    assert!(ask(Launcher::Lutris, "absent").is_err());
    assert!(ask(Launcher::Heroic, "Brume").is_err());
}

/// Une jaquette de boutique : 600 × 900, en JPEG.
fn shop_jpeg() -> Vec<u8> {
    shrink::tests::jpeg(600, 900).bytes
}

fn width(path: &Path) -> u32 {
    image::image_dimensions(path).unwrap().0
}

#[test]
fn a_cover_is_saved_at_the_size_it_is_shown() {
    let mut setup = Setup::new();
    let game = setup.game("Brume", Launcher::Steam, "10");
    let fake = fake(Ok(Fetched::Found(Metadata {
        official_name: None,
        cover: Some(Cover {
            bytes: shop_jpeg(),
            format: ImageFormat::Jpeg,
        }),
    })));
    let mut covers = setup.covers(&fake);
    assert!(settle(&mut covers, &setup.store, DAY_MS));
    let files = setup.files();
    assert_eq!(files, [format!("{}-{DAY_MS}.jpg", game.0)]);
    assert_eq!(
        width(&setup.covers_dir().join(&files[0])),
        tdj_store::COVER_SAVED_WIDTH
    );
}

#[test]
fn covers_saved_by_an_older_version_are_shrunk_at_start() {
    let mut setup = Setup::new();
    let game = setup.game("Brume", Launcher::Steam, "10");
    let name = format!("{}-5.jpg", game.0);
    std::fs::create_dir_all(setup.covers_dir()).unwrap();
    std::fs::write(setup.covers_dir().join(&name), shop_jpeg()).unwrap();
    let outcome = MetadataOutcome::Fetched {
        official_name: None,
        cover: Some(SavedCover {
            file: name.clone(),
            tint: None,
        }),
    };
    setup.store.set_metadata(game, &outcome, 5).unwrap();
    let _covers = setup.covers(&fake(Ok(Fetched::Unknown)));
    let path = setup.covers_dir().join(&name);
    let start = Instant::now();
    while width(&path) != tdj_store::COVER_SAVED_WIDTH {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "jaquette non réduite"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Une jaquette JPEG unie de 600 × 900.
fn plain_jpeg(rgb: [u8; 3]) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbImage::from_pixel(600, 900, image::Rgb(rgb))
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut bytes, 90,
        ))
        .unwrap();
    bytes
}

fn tint_of(store: &Store, game: GameId) -> (Option<f64>, Option<f64>) {
    store
        .connection()
        .query_row(
            "SELECT cover_hue, cover_chroma FROM game_metadata WHERE game_id = ?1",
            [game.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

/// Bleu (OKLCH H ≈ 265°, C ≈ 0,14) : la teinte arrive avec la jaquette.
#[test]
fn a_new_cover_comes_with_its_tint() {
    let mut setup = Setup::new();
    let game = setup.game("Brume", Launcher::Steam, "10");
    let fake = fake(Ok(Fetched::Found(Metadata {
        official_name: None,
        cover: Some(Cover {
            bytes: plain_jpeg([40, 70, 160]),
            format: ImageFormat::Jpeg,
        }),
    })));
    let mut covers = setup.covers(&fake);
    assert!(settle(&mut covers, &setup.store, DAY_MS));
    let (hue, chroma) = tint_of(&setup.store, game);
    assert!(hue.is_some_and(|h| (255.0..275.0).contains(&h)), "{hue:?}");
    assert!(chroma.is_some_and(|c| c > 0.1), "{chroma:?}");
}

/// Les jaquettes d'une version d'avant prennent leur teinte au démarrage ;
/// une illisible est neutre, et n'est pas relue au démarrage suivant.
#[test]
fn covers_saved_by_an_older_version_get_their_tint_at_start() {
    let mut setup = Setup::new();
    let red = setup.game("Brume", Launcher::Steam, "10");
    let broken = setup.game("Trap", Launcher::Steam, "11");
    std::fs::create_dir_all(setup.covers_dir()).unwrap();
    for (game, bytes) in [(red, plain_jpeg([200, 40, 40])), (broken, JPEG.to_vec())] {
        let name = format!("{}-5.jpg", game.0);
        std::fs::write(setup.covers_dir().join(&name), bytes).unwrap();
        setup
            .store
            .connection()
            .execute(
                "INSERT INTO game_metadata (game_id, cover_file, status, last_attempt_at)
                 VALUES (?1, ?2, 'fetched', 5)",
                rusqlite::params![game.0, name],
            )
            .unwrap();
    }
    let mut covers = setup.covers(&fake(Ok(Fetched::Unknown)));
    let start = Instant::now();
    let mut changed = false;
    while !setup.store.untinted_covers().unwrap().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5), "pas de teinte");
        std::thread::sleep(Duration::from_millis(5));
        changed |= covers.poll(&setup.store, 0, false);
    }
    assert!(changed, "les écrans relisent la base");
    let (hue, chroma) = tint_of(&setup.store, red);
    assert!(hue.is_some_and(|h| (15.0..40.0).contains(&h)), "{hue:?}");
    assert!(chroma.is_some_and(|c| c > 0.15), "{chroma:?}");
    assert_eq!(tint_of(&setup.store, broken), (None, Some(0.0)));
}

/// Un jeu GOG installé par Heroic, que le relais ne connaît pas : il prend
/// la jaquette que Heroic a en cache, sans attendre, et le relais n'est
/// jamais redemandé.
#[test]
fn a_game_the_shop_does_not_know_takes_its_local_cover() {
    let mut setup = Setup::new();
    let brume = setup.game("Brume", Launcher::Gog, "1207");
    setup
        .store
        .connection()
        .execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, 'heroic', '1207')",
            [brume.0],
        )
        .unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let fetch: Fetch = Arc::new(move |request: &MetadataRequest, _: &dyn Fn() -> bool| {
        seen.lock().unwrap().push(request.launcher);
        match request.launcher {
            Launcher::Heroic => Ok(Fetched::Found(Metadata {
                official_name: None,
                cover: Some(Cover {
                    bytes: JPEG.to_vec(),
                    format: ImageFormat::Jpeg,
                }),
            })),
            _ => Ok(Fetched::Unknown),
        }
    });
    let mut covers = Covers::new(&setup.store, setup.covers_dir(), fetch);
    assert!(settle(&mut covers, &setup.store, 1_000));
    assert_eq!(setup.files(), [format!("{}-1000.jpg", brume.0)]);
    assert_eq!(setup.name(brume), "Brume");
    let mut restarted = Covers::new(
        &setup.store,
        setup.covers_dir(),
        Arc::new(|_: &MetadataRequest, _: &dyn Fn() -> bool| Err("redemandé".into())),
    );
    assert!(!settle(&mut restarted, &setup.store, 30 * DAY_MS));
    assert_eq!(*asked.lock().unwrap(), [Launcher::Gog, Launcher::Heroic]);
}
