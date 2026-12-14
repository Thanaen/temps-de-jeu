//! Banc d'essai des tests des corrections : une base neuve, ses jeux, ses
//! programmes et leurs sessions, et ce que les écrans en lisent.

// Chaque fichier de test n'en prend qu'une partie.
#![allow(dead_code)]

use std::time::Duration;

use tdj_core::identity::Title;
use tdj_core::model::{Detection, GameId, Precision, ProgramId, SessionId, SourceKind};
use tdj_core::undo::UNDO_DELAY;
use tdj_store::{Error, NewSession, ReadStore, Refused, SessionProgress, Store};

/// 2025-12-06 06:26:40 UTC.
pub const NOW: i64 = 1_765_000_000_000;
pub const DELAY: i64 = UNDO_DELAY.as_millis() as i64;
pub const DAY: &str = "2025-12-06";

/// Le refus d'une correction, ou l'échec du test.
pub fn refused<T: std::fmt::Debug>(result: tdj_store::Result<T>) -> Refused {
    match result {
        Err(Error::Refused(refused)) => refused,
        other => panic!("refus attendu, reçu {other:?}"),
    }
}

pub fn minutes(n: u64) -> Duration {
    Duration::from_secs(n * 60)
}

pub fn title(name: &str) -> Title {
    Title {
        name: name.into(),
        source: SourceKind::Catalog,
        external_id: name.into(),
    }
}

pub struct Fixture {
    pub dir: tempfile::TempDir,
    pub store: Store,
}

impl Fixture {
    pub fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join(tdj_store::DATABASE_FILE)).unwrap();
        Fixture { dir, store }
    }

    pub fn read(&self) -> ReadStore {
        ReadStore::open(&self.dir.path().join(tdj_store::DATABASE_FILE)).unwrap()
    }

    /// Le jeu de ce titre, détecté la veille ; le même s'il existe déjà.
    pub fn game(&mut self, name: &str) -> GameId {
        self.store
            .game_for_title(&title(name), NOW - 86_400_000)
            .unwrap()
    }

    /// Un programme du jeu, ou non reconnu sans jeu.
    pub fn program(&self, identity: &str, game: Option<GameId>) -> ProgramId {
        self.store
            .find_or_create_program(identity, identity, game)
            .unwrap()
            .id
    }

    /// Une session ouverte du programme, commencée il y a une heure.
    pub fn open(&self, program_id: ProgramId) -> SessionId {
        self.store
            .open_session(&NewSession {
                program_id,
                started_at_ms: NOW - 3_600_000,
                local_date: DAY,
                utc_offset_min: 0,
                detection: Detection::Catalog,
                precision: Precision::Full,
            })
            .unwrap()
    }

    /// Une session close du programme : une heure, dont `active` minutes
    /// actives.
    pub fn played(&self, program: ProgramId, active: i64) -> SessionId {
        let session = self.open(program);
        self.store
            .close_session(
                session,
                &SessionProgress {
                    ended_at_ms: NOW - 1_000,
                    active_ms: active * 60_000,
                    launched_ms: 60 * 60_000,
                    precision: Precision::Full,
                },
            )
            .unwrap();
        session
    }

    /// Temps actif que la fiche du jeu compte ; `None` sans fiche.
    pub fn counted(&self, game: GameId) -> Option<Duration> {
        self.read().game_detail(game).unwrap().map(|d| d.active)
    }

    pub fn count(&self, sql: &str) -> i64 {
        self.store
            .connection()
            .query_row(sql, [], |r| r.get(0))
            .unwrap()
    }
}
