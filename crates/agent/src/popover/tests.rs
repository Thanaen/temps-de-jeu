use super::*;

const HERE: Anchor = Anchor {
    x: 1500.,
    y: 1044.,
    width: 24.,
    height: 24.,
};

#[test]
fn a_click_opens_then_closes_the_popover() {
    let now = Instant::now();
    assert_eq!(click(None, now), Click::Open);
    assert_eq!(click(Some(None), now), Click::Close);
}

#[test]
fn the_click_that_took_the_focus_away_does_not_reopen() {
    let exited = Instant::now();
    assert_eq!(
        click(Some(Some(exited)), exited + Duration::from_millis(120)),
        Click::Nothing
    );
    assert_eq!(
        click(Some(Some(exited)), exited + Duration::from_secs(2)),
        Click::Open
    );
}

#[test]
fn the_icon_takes_the_scale_of_its_screen() {
    let screens = [
        Monitor {
            x: 0.,
            y: 0.,
            width: 3840.,
            height: 2160.,
            scale: 2.,
        },
        Monitor {
            x: 3840.,
            y: 0.,
            width: 1920.,
            height: 1080.,
            scale: 1.,
        },
    ];
    let hidpi = Anchor::of(3000., 2100., 48., 48., &screens);
    assert_eq!(
        hidpi,
        Anchor {
            x: 1500.,
            y: 1050.,
            width: 24.,
            height: 24.
        }
    );
    let plain = Anchor::of(5700., 1050., 24., 24., &screens);
    assert_eq!(plain.x, 5700.);
    assert_eq!(Anchor::of(-100., 0., 24., 24., &screens).x, -100.);
}

#[test]
fn the_anchor_argument_is_four_numbers() {
    assert_eq!(HERE.arg(), "1500,1044,24,24");
    assert_eq!(Anchor { x: 12.5, ..HERE }.arg(), "12.5,1044,24,24");
}

/// Les popovers lancés, avec un script pour exécutable.
#[cfg(unix)]
mod launched {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::thread;

    use super::*;

    /// Un faux popover : dit qu'il est à l'écran après `delay`, note ses
    /// arguments, puis attend la fermeture de son entrée.
    fn fake(dir: &tempfile::TempDir, delay: &str) -> PathBuf {
        let exe = dir.path().join("popover");
        let args = dir.path().join("args");
        fs::write(
            &exe,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\nsleep {delay}\necho shown\ncat > /dev/null\n",
                args.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        exe
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "{what}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_second_click_closes_the_launched_popover() {
        let dir = tempfile::tempdir().unwrap();
        let exe = fake(&dir, "0");
        let mut popover = Popover::default();
        popover.click(&exe, HERE, true, Instant::now());
        let args = dir.path().join("args");
        wait_until("lancé", || args.exists());
        assert_eq!(
            fs::read_to_string(&args).unwrap().trim(),
            "--popover --anchor 1500,1044,24,24 --playing"
        );
        let exited = Arc::clone(&popover.shown.as_ref().unwrap().exited);
        popover.click(&exe, HERE, true, Instant::now());
        assert!(popover.shown.is_none());
        wait_until("fermé par son entrée", || lock(&exited).is_some());
        assert!(!popover.too_slow());
    }

    #[test]
    fn two_slow_openings_in_a_row_hand_over_to_the_native_menu() {
        let dir = tempfile::tempdir().unwrap();
        let exe = fake(&dir, "0.4");
        let mut popover = Popover::default();
        for opened in 1..=2 {
            popover.click(&exe, HERE, false, Instant::now());
            let exited = Arc::clone(&popover.shown.as_ref().unwrap().exited);
            wait_until("mesuré", || popover.slow.load(Ordering::Relaxed) == opened);
            popover.click(&exe, HERE, false, Instant::now());
            wait_until("fermé", || lock(&exited).is_some());
        }
        assert!(popover.too_slow());
    }
}
