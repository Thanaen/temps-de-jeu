use super::*;

fn image(kind: ImageKind, byte: u8) -> Image {
    Image {
        kind,
        bytes: vec![byte; 3],
    }
}

#[test]
fn a_deposited_feedback_is_waiting_and_a_draft_is_not() {
    let dir = tempfile::tempdir().unwrap();
    deposit_feedback(dir.path(), "deuxième", &[], 2).unwrap();
    deposit_feedback(dir.path(), "premier", &[], 1).unwrap();
    let draft = dir.path().join(FEEDBACK_DIR).join("3.tmp");
    std::fs::create_dir_all(&draft).unwrap();
    std::fs::write(draft.join(TEXT_FILE), "en cours").unwrap();
    let waiting = waiting_feedback(dir.path());
    let names: Vec<String> = waiting.iter().map(Waiting::name).collect();
    assert_eq!(names, ["1", "2"]);
    assert_eq!(waiting[0].text().unwrap(), "premier");
    assert!(waiting[0].images().is_empty());
}

#[test]
fn a_long_feedback_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    deposit_feedback(dir.path(), &"é".repeat(FEEDBACK_MAX_CHARS + 10), &[], 1).unwrap();
    let text = waiting_feedback(dir.path())[0].text().unwrap();
    assert_eq!(text.chars().count(), FEEDBACK_MAX_CHARS);
}

#[test]
fn no_box_is_no_feedback() {
    let dir = tempfile::tempdir().unwrap();
    assert!(waiting_feedback(dir.path()).is_empty());
}

#[test]
fn the_images_of_a_feedback_come_back_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut images: Vec<Image> = (0..11).map(|n| image(ImageKind::Png, n)).collect();
    images[1] = image(ImageKind::Jpeg, 1);
    deposit_feedback(dir.path(), "avec captures", &images, 7).unwrap();
    let waiting = &waiting_feedback(dir.path())[0];
    let attached = waiting.images();
    assert_eq!(attached.len(), FEEDBACK_MAX_IMAGES);
    let bytes: Vec<Vec<u8>> = attached.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let expected: Vec<Vec<u8>> = (0..10).map(|n| vec![n; 3]).collect();
    assert_eq!(bytes, expected);
    assert_eq!(attached[1].extension().unwrap(), "jpg");
}

#[test]
fn images_marked_sent_stay_marked_and_a_removed_feedback_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    deposit_feedback(dir.path(), "x", &[image(ImageKind::Png, 1)], 1).unwrap();
    let waiting = &waiting_feedback(dir.path())[0];
    assert!(!waiting.images_sent());
    waiting.mark_images_sent().unwrap();
    let again = &waiting_feedback(dir.path())[0];
    assert!(again.images_sent());
    assert_eq!(again.images().len(), 1);
    again.remove().unwrap();
    assert!(waiting_feedback(dir.path()).is_empty());
}
