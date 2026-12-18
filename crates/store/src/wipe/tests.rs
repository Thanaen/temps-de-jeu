use rusqlite::params;

use crate::test_history::{HOUR, SATURDAY, history};

/// Les tables de la base, hors tables internes de SQLite.
fn tables(conn: &rusqlite::Connection) -> Vec<String> {
    let mut statement = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn rows(conn: &rusqlite::Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

#[test]
fn nothing_but_settings_and_app_state_survives() {
    let mut h = history();
    // Un programme écarté, un non reconnu, un temps d'avant le suivi, une
    // jaquette, une session ouverte et un jeu en attente d'effacement.
    h.store
        .find_or_create_program("blender.exe", "Blender", None)
        .unwrap();
    h.sql(
        "INSERT INTO program (identity, display_name, state) VALUES ('outil', 'Outil', 'dismissed')",
        [],
    );
    h.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at) VALUES (?1, 'steam', ?2, 0)",
        params![h.asterie.0, 40 * HOUR],
    );
    h.sql(
        "INSERT INTO game_metadata (game_id, official_name, cover_file, status, last_attempt_at)
         VALUES (?1, 'Astérie', '1-0.jpg', 'fetched', 0)",
        params![h.asterie.0],
    );
    h.sql(
        "UPDATE game SET purge_after = ?2 WHERE id = ?1",
        params![h.prototype.0, SATURDAY + HOUR],
    );
    h.sql(
        "UPDATE session SET is_open = 1 WHERE id = (SELECT MAX(id) FROM session)",
        [],
    );
    h.store.set_internet_access(false).unwrap();
    h.store
        .set_app_state("prior_time_pending", "steam")
        .unwrap();
    assert!(h.read.has_data().unwrap());

    h.store.wipe_all().unwrap();
    h.store.scrub().unwrap();

    let conn = h.store.connection();
    for table in tables(conn) {
        let kept = matches!(table.as_str(), "setting" | "app_state");
        assert_eq!(rows(conn, &table) > 0, kept, "table {table}");
    }
    assert!(!h.store.internet_access().unwrap());
    assert_eq!(
        h.store.prior_time_to_read().unwrap(),
        None,
        "FR-032 : pas d'import après l'effacement, même en attente"
    );
    assert!(!h.read.has_data().unwrap());
    assert_eq!(h.store.next_purge_at().unwrap(), None);
}

/// « Il ne reste sur la machine aucune donnée » (US 7, scénario 3) : ni
/// dans la base, même ce qui avait été renommé ou effacé avant, ni dans son
/// journal.
#[test]
fn erased_names_are_gone_from_the_files() {
    let mut h = history();
    h.sql(
        "UPDATE game SET detected_name = 'Nom remplace' WHERE id = ?1",
        params![h.orbite.0],
    );
    h.store
        .find_or_create_program("c:/secret/ancien.exe", "Ancien", None)
        .unwrap();
    h.sql(
        "DELETE FROM program WHERE identity = 'c:/secret/ancien.exe'",
        [],
    );
    let path = h.store.connection().path().unwrap().to_owned();
    h.store.wipe_all().unwrap();
    h.store.scrub().unwrap();
    for file in [path.clone(), format!("{path}-wal")] {
        let bytes = std::fs::read(&file).unwrap_or_default();
        for name in ["Orbite basse", "c:/secret/ancien.exe", "Astérie"] {
            let found = bytes.windows(name.len()).any(|w| w == name.as_bytes());
            assert!(!found, "{file} : {name}");
        }
    }
}

#[test]
fn a_new_base_has_nothing_to_erase() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    drop(crate::Store::open(&path).unwrap());
    let read = crate::ReadStore::open(&path).unwrap();
    assert!(!read.has_data().unwrap());
}
