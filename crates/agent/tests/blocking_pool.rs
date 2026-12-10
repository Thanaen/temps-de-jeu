//! Garde-fou des réveils de l'agent (docs/perf/boucle-de-suivi.md) : le
//! pool de `blocking`, qu'utilise zbus pour l'icône de zone de notification,
//! ne garde aucun fil une fois inactif. Sous `blocking` 1.7.0, le dernier fil
//! restait en vie et se réveillait deux fois par seconde.
#![cfg(target_os = "linux")]

use std::time::Duration;

fn threads() -> Vec<String> {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
        .map(|comm| comm.trim_end().to_owned())
        .collect()
}

#[test]
fn idle_blocking_threads_exit() {
    futures_lite::future::block_on(blocking::unblock(|| ()));
    assert!(threads().iter().any(|name| name.starts_with("blocking-")));
    // Un fil inactif s'arrête après 500 ms sans travail.
    std::thread::sleep(Duration::from_millis(2000));
    let threads = threads();
    assert!(
        !threads.iter().any(|name| name.starts_with("blocking-")),
        "{threads:?}"
    );
}
