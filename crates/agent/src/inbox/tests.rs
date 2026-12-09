use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;

/// La boucle de `tao` ne se réveille que par la sonnette : chaque dépôt la
/// fait sonner une fois, après que l'entrée est dans la file.
#[test]
fn each_post_rings_once_with_the_input_already_queued() {
    let rings = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&rings);
    let (doorbell, inbox) = channel(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    assert!(doorbell.post(Input::Quit));
    assert!(doorbell.clone().post(Input::Quit));
    assert_eq!(rings.load(Ordering::SeqCst), 2);
    assert!(matches!(inbox.wait(Duration::ZERO), Some(Input::Quit)));
    assert!(matches!(inbox.wait(Duration::ZERO), Some(Input::Quit)));
    assert!(inbox.wait(Duration::ZERO).is_none());
}

#[test]
fn a_stopped_loop_neither_takes_nor_rings() {
    let rings = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&rings);
    let (doorbell, inbox) = channel(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    drop(inbox);
    assert!(!doorbell.post(Input::Quit));
    assert_eq!(rings.load(Ordering::SeqCst), 0);
}
