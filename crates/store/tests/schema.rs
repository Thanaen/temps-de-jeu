//! T009 : la base se crée de zéro, se rouvre sans perte, et refuse ce que
//! data-model.md interdit.

use rusqlite::{Connection, params};
use tdj_core::identity::Title;
use tdj_core::model::{Detection, Launcher, Precision, ProgramState, SourceKind};
use tdj_store::{NewSession, ReadStore, SessionProgress, Store};

fn new_db() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    // Un sous-dossier qui n'existe pas encore : `open` doit le créer.
    let path = dir.path().join("donnees").join(tdj_store::DATABASE_FILE);
    (dir, path)
}

fn is_constraint(err: rusqlite::Error) -> bool {
    matches!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::ConstraintViolation)
    )
}

#[test]
fn created_from_scratch_then_reopened_without_loss() {
    let (_dir, path) = new_db();
    let session = {
        let mut store = Store::open(&path).unwrap();
        let game = store
            .game_for_title(
                &Title {
                    name: "Hades".into(),
                    source: SourceKind::Launcher(Launcher::Steam),
                    external_id: "1145360".into(),
                },
                1,
            )
            .unwrap();
        let program = store
            .find_or_create_program("steam:1145360", "Hades.exe", Some(game))
            .unwrap();
        let session = store
            .open_session(&NewSession {
                program_id: program.id,
                started_at_ms: 0,
                local_date: "2026-12-07",
                utc_offset_min: 60,
                detection: Detection::Launcher(Launcher::Steam),
                precision: Precision::Full,
            })
            .unwrap();
        let progress = SessionProgress {
            ended_at_ms: 3_600_000,
            active_ms: 3_000_000,
            launched_ms: 3_600_000,
            precision: Precision::Full,
        };
        store.close_session(session, &progress).unwrap();
        session
    };

    let store = Store::open(&path).unwrap();
    let conn = store.connection();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 3);
    let mode: String = conn
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    let active: i64 = conn
        .query_row(
            "SELECT active_ms FROM session WHERE id = ?1",
            [session.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(active, 3_000_000);
}

#[test]
fn read_only_access_cannot_write() {
    let (_dir, path) = new_db();
    let _writer = Store::open(&path).unwrap();
    let reader = ReadStore::open(&path).unwrap();
    let n: i64 = reader
        .connection()
        .query_row("SELECT COUNT(*) FROM game", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
    let err = reader
        .connection()
        .execute("INSERT INTO setting VALUES ('internet_access', '0')", [])
        .unwrap_err();
    assert_eq!(err.sqlite_error_code(), Some(rusqlite::ErrorCode::ReadOnly));
}

fn conn_with_game() -> (tempfile::TempDir, Store, i64) {
    let (dir, path) = new_db();
    let mut store = Store::open(&path).unwrap();
    let game = store
        .game_for_title(
            &Title {
                name: "Hades".into(),
                source: SourceKind::Catalog,
                external_id: "hades".into(),
            },
            0,
        )
        .unwrap();
    (dir, store, game.0)
}

fn insert_program(conn: &Connection, state: &str, game_id: Option<i64>) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO program (identity, display_name, state, game_id) VALUES (?1, 'x', ?2, ?3)",
        params![format!("{state}-{game_id:?}"), state, game_id],
    )?;
    Ok(conn.last_insert_rowid())
}

#[test]
fn game_program_needs_a_game() {
    let (_dir, store, game) = conn_with_game();
    let conn = store.connection();
    assert!(is_constraint(
        insert_program(conn, "game", None).unwrap_err()
    ));
    assert!(is_constraint(
        insert_program(conn, "unrecognized", Some(game)).unwrap_err()
    ));
    assert!(is_constraint(
        insert_program(conn, "maybe", None).unwrap_err()
    ));
    insert_program(conn, "game", Some(game)).unwrap();
    insert_program(conn, "unrecognized", None).unwrap();
    // Un programme écarté garde son jeu pendant le délai d'annulation.
    insert_program(conn, "dismissed", Some(game)).unwrap();
}

#[test]
fn program_game_must_exist() {
    let (_dir, store, game) = conn_with_game();
    let err = insert_program(store.connection(), "game", Some(game + 100)).unwrap_err();
    assert!(is_constraint(err));
}

fn insert_session(
    conn: &Connection,
    program: i64,
    start: i64,
    end: i64,
    active: i64,
    launched: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO session (program_id, started_at, ended_at, local_date, utc_offset_min,
                              active_ms, launched_ms, detection, precision, is_open)
         VALUES (?1, ?2, ?3, '2026-12-07', 60, ?4, ?5, 'catalog', 'full', 0)",
        params![program, start, end, active, launched],
    )
}

#[test]
fn session_durations_are_ordered() {
    let (_dir, store, game) = conn_with_game();
    let conn = store.connection();
    let program = insert_program(conn, "game", Some(game)).unwrap();
    insert_session(conn, program, 0, 100, 50, 100).unwrap();
    insert_session(conn, program, 0, 100, 0, 0).unwrap();
    // active_ms <= launched_ms
    assert!(is_constraint(
        insert_session(conn, program, 0, 100, 60, 50).unwrap_err()
    ));
    // started_at <= ended_at
    assert!(is_constraint(
        insert_session(conn, program, 100, 0, 0, 0).unwrap_err()
    ));
    // Durées monotones plus longues que l'écart des instants : horloge murale
    // qui a reculé, accepté.
    insert_session(conn, program, 0, 100, 50, 101).unwrap();
    // 0 <= active_ms
    assert!(is_constraint(
        insert_session(conn, program, 0, 100, -1, 50).unwrap_err()
    ));
    // programme inconnu
    assert!(is_constraint(
        insert_session(conn, program + 100, 0, 100, 0, 0).unwrap_err()
    ));
}

#[test]
fn session_local_date_and_offset_are_checked() {
    let (_dir, store, game) = conn_with_game();
    let conn = store.connection();
    let program = insert_program(conn, "game", Some(game)).unwrap();
    let insert = |date: &str, offset: i64| {
        conn.execute(
            "INSERT INTO session (program_id, started_at, ended_at, local_date, utc_offset_min,
                                  active_ms, launched_ms, detection, precision, is_open)
             VALUES (?1, 0, 0, ?2, ?3, 0, 0, 'catalog', 'full', 0)",
            params![program, date, offset],
        )
    };
    insert("2026-12-07", 840).unwrap();
    assert!(is_constraint(insert("07/12/2026", 60).unwrap_err()));
    assert!(is_constraint(insert("2026-12-07", 900).unwrap_err()));
}

#[test]
fn game_source_is_unique_per_launcher() {
    let (_dir, store, game) = conn_with_game();
    let conn = store.connection();
    let insert = |launcher: &str, id: &str| {
        conn.execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, ?2, ?3)",
            params![game, launcher, id],
        )
    };
    insert("steam", "1145360").unwrap();
    insert("epic", "1145360").unwrap();
    assert!(is_constraint(insert("steam", "1145360").unwrap_err()));
    assert!(is_constraint(insert("xbox", "1").unwrap_err()));
}

#[test]
fn game_cannot_be_merged_into_itself() {
    let (_dir, store, game) = conn_with_game();
    let err = store
        .connection()
        .execute("UPDATE game SET merged_into = id WHERE id = ?1", [game])
        .unwrap_err();
    assert!(is_constraint(err));
}

/// Les listes de valeurs des CHECK et les formes texte de `tdj_core::model`
/// doivent rester d'accord : sinon l'agent écrirait une valeur refusée.
#[test]
fn schema_accepts_every_model_value() {
    let (_dir, store, game) = conn_with_game();
    let conn = store.connection();
    for (i, launcher) in Launcher::ALL.into_iter().enumerate() {
        conn.execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, ?2, ?3)",
            params![
                game,
                SourceKind::Launcher(launcher).as_str(),
                format!("l{i}")
            ],
        )
        .unwrap();
    }
    for kind in [
        SourceKind::Catalog,
        SourceKind::Emulator,
        SourceKind::Manual,
    ] {
        conn.execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, ?2, 'x')",
            params![game, kind.as_str()],
        )
        .unwrap();
    }
    let mut game_program = None;
    for state in [
        ProgramState::Game,
        ProgramState::Unrecognized,
        ProgramState::Dismissed,
    ] {
        let game_id = (state == ProgramState::Game).then_some(game);
        let id = insert_program(conn, state.as_str(), game_id).unwrap();
        if state == ProgramState::Game {
            game_program = Some(id);
        }
    }
    let program = game_program.unwrap();
    let detections = Launcher::ALL.into_iter().map(Detection::Launcher).chain([
        Detection::Catalog,
        Detection::Emulator,
        Detection::Heuristic,
        Detection::User,
    ]);
    for detection in detections {
        for precision in [Precision::Full, Precision::Degraded] {
            conn.execute(
                "INSERT INTO session (program_id, started_at, ended_at, local_date, utc_offset_min,
                                      active_ms, launched_ms, detection, precision, is_open)
                 VALUES (?1, 0, 0, '2026-12-07', 0, 0, 0, ?2, ?3, 0)",
                params![program, detection.to_text(), precision.as_str()],
            )
            .unwrap();
        }
    }
}

/// Une base de la première version (avant #115) passe à la suivante sans
/// rien perdre : ses jaquettes attendent leur teinte.
#[test]
fn a_first_version_database_gains_cover_tints() {
    let (_dir, path) = new_db();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../src/migrations/0001_initial.sql"))
            .unwrap();
        conn.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO game (id, detected_name, created_at) VALUES (1, 'Hades', 0);
             INSERT INTO game_metadata (game_id, official_name, cover_file, status, last_attempt_at)
                 VALUES (1, 'Hades', '1-5.jpg', 'fetched', 5);",
        )
        .unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.untinted_covers().unwrap(), ["1-5.jpg"]);
    let refused = store.connection().execute(
        "UPDATE game_metadata SET cover_hue = 360, cover_chroma = 0.1",
        [],
    );
    assert!(is_constraint(refused.unwrap_err()));
}
