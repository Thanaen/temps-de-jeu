use std::sync::Mutex;

use super::*;

fn store(dir: &Path) -> Store {
    Store::open(&dir.join("tdj.db")).unwrap()
}

/// Les retours et la copie de la base de chaque envoi reçu.
type Jobs = Arc<Mutex<Vec<(Vec<PathBuf>, Option<Vec<u8>>)>>>;

/// Un envoi factice : garde les envois reçus, réussit ou échoue selon `ok`.
fn sender(ok: bool) -> (SendFn, Jobs) {
    let jobs = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&jobs);
    let send: SendFn = Arc::new(move |job: Job| {
        let snapshot = job.snapshot.as_ref().map(|p| std::fs::read(p).unwrap());
        seen.lock().unwrap().push((job.feedback.clone(), snapshot));
        if ok {
            Sent {
                feedback: job.feedback,
                daily: job.snapshot.is_some(),
                errors: Vec::new(),
            }
        } else {
            Sent {
                errors: vec!["refusé".to_owned()],
                ..Sent::default()
            }
        }
    });
    (send, jobs)
}

/// Sonde jusqu'à ce que l'envoi lancé ait répondu.
fn settle(reports: &mut Reports, store: &Store, now: Instant, wall: Timestamp) {
    reports.poll(store, true, now, wall);
    while reports.pending.is_some() {
        std::thread::sleep(Duration::from_millis(5));
        reports.poll(store, true, now, wall);
    }
}

fn wall(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap()
}

const T0: i64 = 1_765_000_000_000;

#[test]
fn the_data_of_the_day_leave_once_a_day_with_a_copy_of_the_base() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let perso = dir.path().join("perso");
    let (send, jobs) = sender(true);
    let mut reports = Reports::new(perso.clone(), send);
    let start = Instant::now();
    settle(&mut reports, &store, start, wall(T0));
    {
        let jobs = jobs.lock().unwrap();
        assert_eq!(jobs.len(), 1);
        let copy = jobs[0].1.as_ref().unwrap();
        assert!(copy.starts_with(b"SQLite format 3\0"));
    }
    // Une heure plus tard : rien à envoyer.
    settle(
        &mut reports,
        &store,
        start + LOOK_EVERY,
        wall(T0 + DAY_MS / 24),
    );
    assert_eq!(jobs.lock().unwrap().len(), 1);
    // Un agent relancé le lendemain s'en souvient, et renvoie.
    let (send, jobs) = sender(true);
    let mut reports = Reports::new(perso.clone(), send);
    settle(&mut reports, &store, start, wall(T0 + DAY_MS / 2));
    assert!(jobs.lock().unwrap().is_empty());
    settle(&mut reports, &store, start + LOOK_EVERY, wall(T0 + DAY_MS));
    assert_eq!(jobs.lock().unwrap().len(), 1);
}

#[test]
fn feedback_leaves_and_is_removed_once_sent() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let perso = dir.path().join("perso");
    tdj_store::perso::deposit_feedback(&perso, "deuxième", &[], 2).unwrap();
    tdj_store::perso::deposit_feedback(&perso, "premier", &[], 1).unwrap();
    let inbox = perso.join("retours");
    let (send, jobs) = sender(true);
    let mut reports = Reports::new(perso.clone(), send);
    settle(&mut reports, &store, Instant::now(), wall(T0));
    let sent = jobs.lock().unwrap()[0].0.clone();
    assert_eq!(sent, [inbox.join("1.txt"), inbox.join("2.txt")]);
    assert!(tdj_store::perso::waiting_feedback(&perso).is_empty());
}

#[test]
fn the_images_of_a_sent_feedback_are_removed_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let perso = dir.path().join("perso");
    let image = tdj_store::perso::Image {
        extension: "png",
        bytes: vec![1, 2, 3],
    };
    tdj_store::perso::deposit_feedback(&perso, "capture", &[image], 1).unwrap();
    let (send, _jobs) = sender(true);
    let mut reports = Reports::new(perso.clone(), send);
    settle(&mut reports, &store, Instant::now(), wall(T0));
    let left: Vec<_> = std::fs::read_dir(perso.join("retours")).unwrap().collect();
    assert!(left.is_empty());
}

#[test]
fn images_are_shown_in_the_issue_from_the_private_repository() {
    let files = [
        File {
            path: "retours/7/1.png".to_owned(),
            bytes: Vec::new(),
        },
        File {
            path: "retours/7/2.jpg".to_owned(),
            bytes: Vec::new(),
        },
    ];
    let github = Repo {
        api: tdj_net::perso::github_api("moi/prive"),
        token: String::new(),
    };
    assert_eq!(
        images_markdown(&github, &files),
        "\n\n![Capture 1](https://github.com/moi/prive/blob/main/retours/7/1.png?raw=true)\
         \n![Capture 2](https://github.com/moi/prive/blob/main/retours/7/2.jpg?raw=true)"
    );
}

#[test]
fn a_failure_keeps_the_feedback_and_waits_before_retrying() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let perso = dir.path().join("perso");
    tdj_store::perso::deposit_feedback(&perso, "premier", &[], 1).unwrap();
    let (send, jobs) = sender(false);
    let mut reports = Reports::new(perso.clone(), send);
    let start = Instant::now();
    settle(&mut reports, &store, start, wall(T0));
    assert_eq!(tdj_store::perso::waiting_feedback(&perso).len(), 1);
    settle(&mut reports, &store, start + LOOK_EVERY, wall(T0));
    assert_eq!(jobs.lock().unwrap().len(), 1);
    settle(&mut reports, &store, start + AFTER_FAILURE, wall(T0));
    assert_eq!(jobs.lock().unwrap().len(), 2);
}

#[test]
fn nothing_leaves_while_internet_access_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    let (send, jobs) = sender(true);
    let mut reports = Reports::new(dir.path().join("perso"), send);
    reports.poll(&store, false, Instant::now(), wall(T0));
    assert!(reports.pending.is_none());
    assert!(jobs.lock().unwrap().is_empty());
}

#[test]
fn an_issue_title_is_the_first_line_shortened() {
    assert_eq!(title("\n  Le graphe saute  \nDétails"), "Le graphe saute");
    assert_eq!(title(""), "Retour");
    assert_eq!(title(&"a".repeat(100)), format!("{}…", "a".repeat(72)));
}
