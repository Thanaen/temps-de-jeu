//! Temps de GOG Galaxy (T068) sur `tests/fixtures/gog/galaxy.sql`.

use std::path::PathBuf;
use std::time::Duration;

use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::Launcher;
use tdj_launchers::gog::Gog;
use tdj_launchers::{CatalogError, LauncherCatalog};

#[test]
fn galaxy_time_of_gog_games_only_all_accounts_together() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("galaxy-2.0.db");
    let sql = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gog/galaxy.sql"),
    )
    .unwrap();
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(&sql)
        .unwrap();
    assert_eq!(
        Gog::new(db).prior_playtime().unwrap(),
        [PriorPlaytime {
            launcher: Launcher::Gog,
            external_id: "1207664663".into(),
            total: Duration::from_secs(130 * 60),
        }]
    );
}

#[test]
fn without_galaxy_gog_has_no_time() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        Gog::new(dir.path().join("galaxy-2.0.db")).prior_playtime(),
        Err(CatalogError::NotInstalled)
    ));
}

#[test]
fn an_unreadable_galaxy_base_is_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("galaxy-2.0.db");
    std::fs::write(&db, "pas une base").unwrap();
    assert!(matches!(
        Gog::new(db).prior_playtime(),
        Err(CatalogError::Format { .. })
    ));
}
