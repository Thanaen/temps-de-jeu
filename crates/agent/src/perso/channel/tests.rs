use std::sync::Mutex;

use super::*;

/// Une recherche factice : note le numéro reçu, pose `answers` l'une après
/// l'autre dans `dir`.
fn fetch(dir: &Path, answers: Vec<Option<u64>>) -> (Fetch, Arc<Mutex<Vec<u64>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let answers = Mutex::new(answers.into_iter());
    let (dir, seen) = (dir.to_owned(), Arc::clone(&asked));
    let fetch: Fetch = Arc::new(move |newer_than, _online| {
        seen.lock().unwrap().push(newer_than);
        let Some(number) = answers.lock().unwrap().next().flatten() else {
            return Ok(None);
        };
        let path = dir.join(format!("{number}-{ASSET}"));
        let bytes = format!("build {number}").into_bytes();
        write_executable(&path, &bytes).unwrap();
        Ok(Some(Staged {
            number,
            path,
            sha256: sha256(&bytes),
        }))
    });
    (fetch, asked)
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).into()
}

/// Sonde jusqu'à ce que la recherche lancée ait répondu.
fn settle(update: &mut SelfUpdate, now: Instant) {
    update.poll(true, now);
    while update.pending.is_some() {
        std::thread::sleep(Duration::from_millis(5));
        update.poll(true, now);
    }
}

#[test]
fn a_newer_build_is_staged() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fetch(dir.path(), vec![Some(5)]);
    let mut update = SelfUpdate::new(3, dir.path().to_owned(), fetch);
    settle(&mut update, Instant::now());
    assert_eq!(*asked.lock().unwrap(), [3]);
    let staged = update.staged.clone().unwrap();
    assert_eq!(staged.number, 5);
    assert!(staged.path.exists());
}

#[test]
fn nothing_is_asked_while_internet_access_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fetch(dir.path(), vec![Some(5)]);
    let mut update = SelfUpdate::new(3, dir.path().to_owned(), fetch);
    update.poll(false, Instant::now());
    assert!(update.pending.is_none());
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn the_search_runs_once_an_hour() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fetch(dir.path(), vec![None, None]);
    let mut update = SelfUpdate::new(3, dir.path().to_owned(), fetch);
    let start = Instant::now();
    settle(&mut update, start);
    settle(&mut update, start + Duration::from_secs(59 * 60));
    assert_eq!(asked.lock().unwrap().len(), 1);
    settle(&mut update, start + CHECK_EVERY);
    assert_eq!(asked.lock().unwrap().len(), 2);
}

/// Pendant une longue session, une version plus récente remplace celle qui
/// attendait, dont le fichier part.
#[test]
fn a_newer_build_replaces_the_one_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, asked) = fetch(dir.path(), vec![Some(5), Some(6)]);
    let mut update = SelfUpdate::new(3, dir.path().to_owned(), fetch);
    let start = Instant::now();
    settle(&mut update, start);
    let first = update.staged.clone().unwrap().path;
    settle(&mut update, start + CHECK_EVERY);
    assert_eq!(*asked.lock().unwrap(), [3, 5]);
    assert_eq!(update.staged.as_ref().unwrap().number, 6);
    assert!(!first.exists());
}

#[test]
fn no_restart_while_a_session_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let (fetch, _asked) = fetch(dir.path(), vec![Some(5)]);
    let mut update = SelfUpdate::new(3, dir.path().to_owned(), fetch);
    settle(&mut update, Instant::now());
    assert!(!update.restart(|| false));
    assert!(update.staged.is_some());
}

#[test]
fn leftover_downloads_are_cleared_at_start_but_not_the_previous_executable() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(format!("9-{ASSET}")), b"vieux").unwrap();
    std::fs::write(dir.path().join(PREVIOUS), b"copie").unwrap();
    let (fetch, _asked) = fetch(dir.path(), vec![]);
    let _update = SelfUpdate::new(3, dir.path().to_owned(), fetch);
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, [PREVIOUS]);
}

#[test]
fn a_staged_file_changed_on_disk_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("app");
    std::fs::write(&exe, b"en marche").unwrap();
    let staged = Staged {
        number: 5,
        path: dir.path().join("5-app"),
        sha256: sha256(b"attendu"),
    };
    std::fs::write(&staged.path, b"autre chose").unwrap();
    assert!(replace(&exe, &staged, &dir.path().join(PREVIOUS)).is_err());
    assert_eq!(std::fs::read(&exe).unwrap(), b"en marche");
}
