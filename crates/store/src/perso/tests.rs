use super::*;

#[test]
fn a_deposited_feedback_is_waiting_and_a_draft_is_not() {
    let dir = tempfile::tempdir().unwrap();
    deposit_feedback(dir.path(), "deuxième", &[], 2).unwrap();
    deposit_feedback(dir.path(), "premier", &[], 1).unwrap();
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
    deposit_feedback(dir.path(), &"é".repeat(FEEDBACK_MAX_CHARS + 10), &[], 1).unwrap();
    let text = std::fs::read_to_string(&waiting_feedback(dir.path())[0]).unwrap();
    assert_eq!(text.chars().count(), FEEDBACK_MAX_CHARS);
}

#[test]
fn no_box_is_no_feedback() {
    let dir = tempfile::tempdir().unwrap();
    assert!(waiting_feedback(dir.path()).is_empty());
}

fn image(extension: &'static str, byte: u8) -> Image {
    Image {
        extension,
        bytes: vec![byte; 3],
    }
}

#[test]
fn the_images_of_a_feedback_come_back_in_order_and_are_not_feedback() {
    let dir = tempfile::tempdir().unwrap();
    let images: Vec<Image> = (0..11).map(|n| image("png", n)).collect();
    deposit_feedback(dir.path(), "avec captures", &images, 7).unwrap();
    deposit_feedback(dir.path(), "autre", &[image("jpg", 9)], 70).unwrap();
    let waiting = waiting_feedback(dir.path());
    assert_eq!(waiting.len(), 2);
    let attached = attachments(&waiting[0]);
    assert_eq!(attached.len(), FEEDBACK_MAX_IMAGES);
    assert_eq!(attached[1], dir.path().join(FEEDBACK_DIR).join("7-2.png"));
    assert_eq!(attached[9], dir.path().join(FEEDBACK_DIR).join("7-10.png"));
    assert_eq!(std::fs::read(&attached[9]).unwrap(), vec![9; 3]);
    assert_eq!(
        attachments(&waiting[1]),
        [dir.path().join(FEEDBACK_DIR).join("70-1.jpg")]
    );
}
