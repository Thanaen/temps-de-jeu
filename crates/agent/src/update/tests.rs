use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;

const HOUR_MS: i64 = 60 * 60 * 1000;

/// Une fausse requête : rend `answer` et note l'`ETag` reçu.
struct Fake {
    asked: Arc<Mutex<Vec<Option<String>>>>,
    fetch: Fetch,
}

fn fake(answer: Result<Fetched, String>) -> Fake {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let fetch: Fetch = Arc::new(move |etag| {
        seen.lock().unwrap().push(etag);
        answer.clone()
    });
    Fake { asked, fetch }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("tdj.db")).unwrap();
    (dir, store)
}

/// Sonde jusqu'à ce que la réponse soit rangée.
fn settle(updates: &mut Updates, store: &Store, now_ms: i64) {
    updates.poll(store, now_ms);
    let start = Instant::now();
    while updates.pending.is_some() {
        assert!(start.elapsed() < Duration::from_secs(5), "pas de réponse");
        std::thread::sleep(Duration::from_millis(5));
        updates.poll(store, now_ms);
    }
}

fn latest(tag: &str, etag: &str) -> Result<Fetched, String> {
    Ok(Fetched::Latest {
        tag: tag.to_owned(),
        etag: Some(etag.to_owned()),
    })
}

#[test]
fn a_newer_release_is_signalled_and_survives_a_restart() {
    let (_dir, store) = store();
    let fake = fake(latest("v0.2.0", "\"e1\""));
    let mut updates = Updates::new(&store, "0.1.0", Arc::clone(&fake.fetch));
    assert_eq!(updates.available(), None);
    settle(&mut updates, &store, 1_000);
    assert_eq!(updates.available().as_deref(), Some("0.2.0"));
    let restarted = Updates::new(&store, "0.1.0", fake.fetch);
    assert_eq!(restarted.available().as_deref(), Some("0.2.0"));
    assert_eq!(*fake.asked.lock().unwrap(), [None]);
}

#[test]
fn at_most_once_a_day_even_across_restarts() {
    let (_dir, store) = store();
    let fake = fake(Ok(Fetched::NotModified));
    let mut updates = Updates::new(&store, "0.1.0", Arc::clone(&fake.fetch));
    settle(&mut updates, &store, 0);
    settle(&mut updates, &store, 23 * HOUR_MS);
    let mut restarted = Updates::new(&store, "0.1.0", Arc::clone(&fake.fetch));
    settle(&mut restarted, &store, 23 * HOUR_MS);
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
    settle(&mut restarted, &store, 24 * HOUR_MS);
    assert_eq!(fake.asked.lock().unwrap().len(), 2);
}

#[test]
fn a_failed_request_waits_a_day_too() {
    let (_dir, store) = store();
    let fake = fake(Err("hors ligne".to_owned()));
    let mut updates = Updates::new(&store, "0.1.0", Arc::clone(&fake.fetch));
    settle(&mut updates, &store, 0);
    settle(&mut updates, &store, HOUR_MS);
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
    assert_eq!(updates.available(), None);
}

#[test]
fn the_etag_goes_back_and_not_modified_keeps_the_release() {
    let (_dir, store) = store();
    let first = fake(latest("v0.3.0", "\"e1\""));
    let mut updates = Updates::new(&store, "0.1.0", first.fetch);
    settle(&mut updates, &store, 0);
    let second = fake(Ok(Fetched::NotModified));
    let mut updates = Updates::new(&store, "0.1.0", Arc::clone(&second.fetch));
    settle(&mut updates, &store, 25 * HOUR_MS);
    assert_eq!(*second.asked.lock().unwrap(), [Some("\"e1\"".to_owned())]);
    assert_eq!(updates.available().as_deref(), Some("0.3.0"));
}

#[test]
fn an_app_already_up_to_date_signals_nothing() {
    let (_dir, store) = store();
    let fake = fake(latest("v0.1.0", "\"e1\""));
    let mut updates = Updates::new(&store, "0.1.0", fake.fetch);
    settle(&mut updates, &store, 0);
    assert_eq!(updates.available(), None);
}

/// FR-036 : « Accès à Internet » coupé, aucune requête.
#[test]
fn internet_access_off_means_no_request() {
    let (_dir, store) = store();
    store.set_internet_access(false).unwrap();
    let fake = fake(latest("v0.2.0", "\"e1\""));
    let mut updates = Updates::new(&store, "0.1.0", Arc::clone(&fake.fetch));
    settle(&mut updates, &store, 0);
    assert!(fake.asked.lock().unwrap().is_empty());
    assert_eq!(updates.available(), None);
}

#[test]
fn a_clock_turned_back_does_not_block_the_check() {
    assert!(due(Some(10 * HOUR_MS), HOUR_MS));
    assert!(!due(Some(HOUR_MS), 10 * HOUR_MS));
    assert!(due(None, 0));
}

/// Une base qui refuse d'écrire n'ouvre pas la porte à une requête par
/// sondage.
#[test]
fn a_failed_write_still_waits_a_day() {
    let (_dir, store) = store();
    store
        .connection()
        .execute_batch(
            "CREATE TRIGGER no_write BEFORE INSERT ON app_state
             BEGIN SELECT RAISE(ABORT, 'lecture seule'); END;",
        )
        .unwrap();
    let fake = fake(Ok(Fetched::NotModified));
    let mut updates = Updates::new(&store, "0.1.0", Arc::clone(&fake.fetch));
    settle(&mut updates, &store, 0);
    settle(&mut updates, &store, HOUR_MS);
    settle(&mut updates, &store, 2 * HOUR_MS);
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
}

#[test]
fn only_a_higher_release_is_newer() {
    assert_eq!(newer("0.1.0", "v0.2.0").as_deref(), Some("0.2.0"));
    assert_eq!(newer("0.1.0", "1.0").as_deref(), Some("1.0"));
    assert_eq!(newer("0.9.9", "v0.10.0").as_deref(), Some("0.10.0"));
    assert_eq!(newer("0.2.0-beta.1", "v0.2.0").as_deref(), Some("0.2.0"));
    assert_eq!(newer("0.1.0", "v0.1.0+build.7"), None);
    assert_eq!(newer("0.1.0", "v0.1.0"), None);
    assert_eq!(newer("0.2.0", "v0.1.9"), None);
    assert_eq!(newer("0.1.0", "v0.2.0-beta.1"), None);
    for unreadable in ["", "v", "nightly", "v1.2.3.4", "v1..2", "v-1.0.0"] {
        assert_eq!(newer("0.1.0", unreadable), None, "{unreadable:?}");
    }
}
