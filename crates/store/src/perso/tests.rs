use super::*;

#[test]
fn a_deposited_feedback_is_waiting_and_a_draft_is_not() {
    let dir = tempfile::tempdir().unwrap();
    deposit_feedback(dir.path(), "deuxième", 2).unwrap();
    deposit_feedback(dir.path(), "premier", 1).unwrap();
    std::fs::write(dir.path().join(FEEDBACK_DIR).join("3.tmp"), "en cours").unwrap();
    let waiting = waiting_feedback(dir.path());
    assert_eq!(
        waiting,
        [
            dir.path().join(FEEDBACK_DIR).join("1.txt"),
            dir.path().join(FEEDBACK_DIR).join("2.txt"),
        ]
    );
    assert_eq!(std::fs::read_to_string(&waiting[0]).unwrap(), "premier");
}

#[test]
fn a_long_feedback_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    deposit_feedback(dir.path(), &"é".repeat(FEEDBACK_MAX_CHARS + 10), 1).unwrap();
    let text = std::fs::read_to_string(&waiting_feedback(dir.path())[0]).unwrap();
    assert_eq!(text.chars().count(), FEEDBACK_MAX_CHARS);
}

#[test]
fn no_box_is_no_feedback() {
    let dir = tempfile::tempdir().unwrap();
    assert!(waiting_feedback(dir.path()).is_empty());
}
