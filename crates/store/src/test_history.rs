//! Historique connu partagé par les tests des requêtes de lecture.

use std::time::Duration;

use jiff::civil::date;
use rusqlite::params;
use tdj_core::identity::Title;
use tdj_core::model::{Detection, GameId, Launcher, Precision, ProgramId, SourceKind};
use tdj_core::platform::Weekday;
use tdj_core::week::Week;

use crate::{NewSession, ReadStore, Store};

pub(crate) const STEAM: SourceKind = SourceKind::Launcher(Launcher::Steam);
pub(crate) const HOUR: i64 = 3_600_000;
/// Le samedi 5 décembre 2026 à minuit, en UTC.
pub(crate) const SATURDAY: i64 = 1_796_428_800_000;

/// La semaine du lundi 30 novembre 2026.
pub(crate) fn this_week() -> Week {
    Week::containing(date(2026, 12, 5), Weekday::Monday)
}

pub(crate) fn hours(n: i64) -> Duration {
    Duration::from_millis((n * HOUR) as u64)
}

pub(crate) fn half_hours(duration: Duration) -> u64 {
    duration.as_secs() / 1_800
}

/// Un historique connu : trois jeux (dont un fusionné dans un autre), un
/// programme non reconnu, une session supprimée, sur deux semaines.
pub(crate) struct History {
    pub(crate) _dir: tempfile::TempDir,
    pub(crate) store: Store,
    pub(crate) read: ReadStore,
    pub(crate) asterie: GameId,
    pub(crate) orbite: GameId,
    pub(crate) prototype: GameId,
}

pub(crate) fn history() -> History {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    let mut store = Store::open(&path).unwrap();
    let mut game = |name: &str, id: &str| {
        store
            .game_for_title(
                &Title {
                    name: name.into(),
                    source: STEAM,
                    external_id: id.into(),
                },
                0,
            )
            .unwrap()
    };
    let asterie = game("Astérie", "1");
    let orbite = game("Orbite basse", "2");
    let prototype = game("Prototype Lumen", "3");
    let history = History {
        read: ReadStore::open(&path).unwrap(),
        _dir: dir,
        store,
        asterie,
        orbite,
        prototype,
    };
    // Semaine du 30 novembre (lundi) : Astérie 1 h le lundi et 2 h le
    // vendredi, Orbite basse 1 h le vendredi, le prototype 30 min le jeudi.
    history.play(asterie, "2026-11-30", -5 * 24 * HOUR + 21 * HOUR, 0, HOUR);
    history.play(asterie, "2026-12-04", -24 * HOUR + 20 * HOUR, 0, 2 * HOUR);
    history.play(orbite, "2026-12-04", -24 * HOUR + 18 * HOUR, 0, HOUR);
    history.play(
        prototype,
        "2026-12-03",
        -2 * 24 * HOUR + 10 * HOUR,
        0,
        HOUR / 2,
    );
    // Semaine d'avant : Astérie 3 h le mardi 24, 1 h le samedi 28.
    history.play(
        asterie,
        "2026-11-24",
        -11 * 24 * HOUR + 22 * HOUR,
        0,
        3 * HOUR,
    );
    history.play(asterie, "2026-11-28", -7 * 24 * HOUR + 9 * HOUR, 0, HOUR);
    history
}

impl History {
    /// Une session de `active_ms` qui a commencé `SATURDAY + offset_ms`.
    pub(crate) fn play(
        &self,
        game: GameId,
        date: &str,
        offset_ms: i64,
        utc_offset_min: i32,
        active_ms: i64,
    ) {
        let program = self
            .store
            .find_or_create_program(&format!("exe-{}", game.0), "exe", Some(game))
            .unwrap()
            .id;
        self.session(
            program,
            date,
            SATURDAY + offset_ms,
            utc_offset_min,
            active_ms,
        );
    }

    /// Une session de `active_ms` sans pause : elle dure autant.
    pub(crate) fn session(
        &self,
        program: ProgramId,
        date: &str,
        at: i64,
        utc_offset_min: i32,
        active_ms: i64,
    ) {
        self.session_lasting(program, date, at, utc_offset_min, active_ms, active_ms);
    }

    pub(crate) fn session_lasting(
        &self,
        program: ProgramId,
        date: &str,
        at: i64,
        utc_offset_min: i32,
        active_ms: i64,
        length_ms: i64,
    ) {
        let id = self
            .store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms: at,
                local_date: date,
                utc_offset_min,
                detection: Detection::Catalog,
                precision: Precision::Full,
            })
            .unwrap();
        self.store
            .connection()
            .execute(
                "UPDATE session SET active_ms = ?2, launched_ms = ?3, ended_at = started_at + ?3,
                                    is_open = 0 WHERE id = ?1",
                params![id.0, active_ms, length_ms],
            )
            .unwrap();
    }

    pub(crate) fn sql(&self, sql: &str, args: impl rusqlite::Params) {
        self.store.connection().execute(sql, args).unwrap();
    }
}

/// Un historique de `days` jours d'un autre jeu (une session par jour),
/// et la dernière semaine du jeu 1 (dix sessions) : l'accueil et la fiche du
/// jeu 1 ont la même chose à montrer quelle que soit la longueur de
/// l'historique.
pub(crate) fn long_history(days: i64) -> (tempfile::TempDir, ReadStore) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    drop(Store::open(&path).unwrap());
    let mut conn = rusqlite::Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    for game in [1, 2] {
        tx.execute(
            "INSERT INTO game (id, detected_name, created_at) VALUES (?1, ?2, 0)",
            params![game, format!("Jeu {game}")],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO program (id, identity, display_name, state, game_id)
             VALUES (?1, ?2, ?2, 'game', ?1)",
            params![game, format!("jeu{game}")],
        )
        .unwrap();
    }
    let session = |game: i64, start: i64| {
        let day = jiff::tz::TimeZone::UTC
            .to_datetime(jiff::Timestamp::from_millisecond(start).unwrap())
            .date();
        tx.execute(
            "INSERT INTO session (program_id, origin_game_id, started_at, ended_at, local_date,
                 utc_offset_min, active_ms, launched_ms, detection, precision, is_open)
             VALUES (?1, ?1, ?2, ?3, ?4, 0, ?5, ?5, 'launcher:steam', 'full', 0)",
            params![game, start, start + HOUR, day.to_string(), HOUR],
        )
        .unwrap();
    };
    for day in (1..=days).rev() {
        session(2, SATURDAY - day * 24 * HOUR);
    }
    for n in 0..10 {
        session(1, SATURDAY - n * 12 * HOUR + 18 * HOUR);
    }
    tx.commit().unwrap();
    (dir, ReadStore::open(&path).unwrap())
}

/// Une connexion dont on compte le travail : la base de l'agent ou celle de
/// l'interface.
pub(crate) trait Counted {
    fn conn(&mut self) -> &mut rusqlite::Connection;
}

impl Counted for Store {
    fn conn(&mut self) -> &mut rusqlite::Connection {
        &mut self.conn
    }
}

impl Counted for ReadStore {
    fn conn(&mut self) -> &mut rusqlite::Connection {
        &mut self.conn
    }
}

/// Pas de la machine virtuelle de SQLite pendant `work` : le travail fait,
/// indépendant de la vitesse de la machine.
pub(crate) fn vm_steps<S: Counted>(store: &mut S, work: impl FnOnce(&mut S)) -> u64 {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    let steps = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&steps);
    store
        .conn()
        .progress_handler(
            1,
            Some(move || {
                counter.fetch_add(1, Ordering::Relaxed);
                false
            }),
        )
        .unwrap();
    work(store);
    store
        .conn()
        .progress_handler(0, None::<fn() -> bool>)
        .unwrap();
    steps.load(Ordering::Relaxed)
}
