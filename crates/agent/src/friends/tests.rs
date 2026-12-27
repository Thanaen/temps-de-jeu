use std::sync::Mutex;

use tdj_core::friends::{Friend, Tie};
use tdj_core::identity::Title;
use tdj_core::model::{Detection, GameId, Launcher, Precision, SourceKind};
use tdj_store::{NewSession, ReadStore};

use super::*;

const APP: u32 = 1_867_240;

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    read: ReadStore,
    game: GameId,
    friends: Friends,
    /// Ce que Steam répond, et combien de fois il a été interrogé.
    steam: Arc<Mutex<(Option<Reading>, u32)>>,
    start: Instant,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let mut store = Store::open(&path).unwrap();
        let title = Title {
            name: "Astérie".into(),
            source: SourceKind::Launcher(Launcher::Steam),
            external_id: APP.to_string(),
        };
        let game = store.game_for_title(&title, 0).unwrap();
        let steam = Arc::new(Mutex::new((Some(together(APP)), 0)));
        let asked = Arc::clone(&steam);
        Fixture {
            read: ReadStore::open(&path).unwrap(),
            _dir: dir,
            store,
            game,
            friends: Friends::new(Arc::new(move || {
                let mut steam = asked.lock().unwrap();
                steam.1 += 1;
                steam.0.clone()
            })),
            steam,
            start: Instant::now(),
        }
    }

    fn session(&self) -> SessionId {
        let program = self
            .store
            .find_or_create_program("steam:1867240", "a.exe", Some(self.game))
            .unwrap()
            .id;
        self.store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms: 0,
                local_date: "2026-12-27",
                utc_offset_min: 60,
                detection: Detection::Launcher(Launcher::Steam),
                precision: Precision::Full,
            })
            .unwrap()
    }

    /// Un sondage `seconds` après le début, joués sans pause, puis un autre
    /// qui reprend le relevé demandé, une fois arrivé.
    fn poll(&mut self, seconds: u64, open: Option<SessionId>) {
        let playing = open.map(|session| playing(session, 0, seconds));
        self.poll_playing(seconds, playing);
    }

    fn poll_playing(&mut self, seconds: u64, open: Option<Playing>) {
        let now = self.start + Duration::from_secs(seconds);
        let playing = |_: &Store| open.iter().cloned().collect();
        self.friends.poll(&mut self.store, playing, now);
        while !self.friends.is_settled() {
            std::thread::yield_now();
            self.friends.poll(&mut self.store, playing, now);
        }
    }

    fn asked(&self) -> u32 {
        self.steam.lock().unwrap().1
    }

    /// Le temps passé avec Ada, en secondes.
    fn with_ada(&self) -> Option<u64> {
        let detail = self.read.game_detail(self.game).unwrap().unwrap();
        detail.friends.first().map(|ada| ada.together.as_secs())
    }
}

fn playing(session: SessionId, started_at: i64, active: u64) -> Playing {
    Playing {
        apps: vec![APP],
        session,
        started_at: Timestamp(started_at),
        active_ms: i64::try_from(active).unwrap() * 1000,
    }
}

fn together(app: u32) -> Reading {
    Reading {
        app,
        placed: true,
        friends: vec![Friend {
            external_id: "9".into(),
            name: "Ada".into(),
            tie: Tie::Together,
        }],
    }
}

#[test]
fn a_reading_a_minute_counts_the_time_since_the_one_before() {
    let mut fx = Fixture::new();
    let session = fx.session();
    fx.poll(0, Some(session));
    assert_eq!(fx.with_ada(), None, "rien avant le premier relevé");
    fx.poll(30, Some(session));
    assert_eq!(fx.asked(), 1, "pas plus d'un relevé par minute");
    fx.poll(60, Some(session));
    fx.poll(125, Some(session));
    assert_eq!((fx.asked(), fx.with_ada()), (3, Some(125)));
}

#[test]
fn steam_is_not_asked_without_a_steam_game() {
    let mut fx = Fixture::new();
    fx.poll(0, None);
    fx.poll(600, None);
    assert_eq!(fx.asked(), 0);
}

#[test]
fn a_gap_another_session_or_another_game_counts_nothing() {
    let mut fx = Fixture::new();
    let first = fx.session();
    fx.poll(0, Some(first));
    // L'ordinateur a dormi, ou Steam n'a plus répondu.
    fx.poll(3_600, Some(first));
    assert_eq!(fx.with_ada(), None);
    // Le jeu relancé : la session d'avant ne donne pas son temps.
    let second = fx.session();
    fx.poll(3_660, Some(second));
    assert_eq!(fx.with_ada(), None);
    // Steam dit un autre jeu que celui de la session.
    fx.steam.lock().unwrap().0 = Some(together(42));
    fx.poll(3_720, Some(second));
    assert_eq!(fx.with_ada(), None);
}

/// Un ami n'a jamais plus de temps que la session : seul le temps actif
/// compte.
#[test]
fn only_active_time_counts() {
    let mut fx = Fixture::new();
    let session = fx.session();
    for (seconds, active, ada) in [
        (0, 0, None),
        (60, 60, Some(60)),
        // Parti en laissant le jeu ouvert.
        (120, 60, Some(60)),
        (180, 60, Some(60)),
        (240, 100, Some(100)),
    ] {
        fx.poll_playing(seconds, Some(playing(session, 0, active)));
        assert_eq!(fx.with_ada(), ada, "à {seconds} s");
    }
}

/// Cinq minutes de cinématique, comptées d'un coup à la première action : Ada,
/// arrivée au dernier relevé, n'en reçoit que la dernière minute.
#[test]
fn a_friend_gets_no_time_from_before_the_last_reading() {
    let mut fx = Fixture::new();
    let session = fx.session();
    let alone = Reading {
        friends: Vec::new(),
        ..together(APP)
    };
    fx.steam.lock().unwrap().0 = Some(alone);
    for seconds in [0, 60, 120, 180, 240] {
        fx.poll_playing(seconds, Some(playing(session, 0, 0)));
    }
    fx.steam.lock().unwrap().0 = Some(together(APP));
    fx.poll_playing(300, Some(playing(session, 0, 300)));
    assert_eq!(fx.with_ada(), Some(60));
}

/// « Tout effacer » pendant une partie : la base redonne le même numéro à la
/// session suivante, qui ne reçoit rien d'avant.
#[test]
fn a_new_session_with_the_same_number_starts_over() {
    let mut fx = Fixture::new();
    let session = fx.session();
    fx.poll_playing(0, Some(playing(session, 0, 500)));
    fx.poll_playing(60, Some(playing(session, 9, 30)));
    assert_eq!(fx.with_ada(), None);
    fx.poll_playing(120, Some(playing(session, 9, 90)));
    assert_eq!(fx.with_ada(), Some(60));
}

#[test]
fn a_missed_reading_is_caught_up_by_the_next() {
    let mut fx = Fixture::new();
    let session = fx.session();
    fx.poll(0, Some(session));
    fx.steam.lock().unwrap().0 = None;
    fx.poll(60, Some(session));
    fx.steam.lock().unwrap().0 = Some(together(APP));
    fx.poll(120, Some(session));
    assert_eq!(fx.with_ada(), Some(120));
}

#[test]
fn a_program_that_does_not_answer_a_reading_gives_none() {
    // L'exécutable des tests refuse l'argument ; un chemin absent ne se
    // lance pas.
    assert_eq!(read_apart(&std::env::current_exe().unwrap()), None);
    assert_eq!(read_apart(Path::new("absent-tdj.exe")), None);
}
