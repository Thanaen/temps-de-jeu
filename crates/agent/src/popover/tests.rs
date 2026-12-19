use super::*;

fn at(base: Instant, ms: u64) -> Instant {
    base + Duration::from_millis(ms)
}

/// Le popover `id` à l'écran à `at`, `ms` après son lancement.
fn shown(id: u64, ms: u64, at: Instant) -> Report {
    Report::Shown {
        id,
        after: Duration::from_millis(ms),
        at,
    }
}

/// Plus lent que [`SLOW`].
const LATE: u64 = 450;

#[test]
fn a_click_opens_and_the_next_one_closes() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    assert_eq!(popovers.click(t), Click::Open(0));
    assert_eq!(popovers.click(at(t, 2000)), Click::Close);
    assert_eq!(popovers.click(at(t, 4000)), Click::Open(1));
}

#[test]
fn a_double_click_does_not_close_what_it_opened() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    assert_eq!(popovers.click(t), Click::Open(0));
    assert_eq!(popovers.click(at(t, 200)), Click::Nothing);
    assert_eq!(popovers.click(at(t, 2000)), Click::Close);
}

/// Sous Windows, chaque relâcher d'un double-clic arrive en clic.
#[test]
fn a_double_click_does_not_reopen_what_it_closed() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    assert_eq!(popovers.click(t), Click::Open(0));
    assert_eq!(popovers.click(at(t, 2000)), Click::Close);
    assert_eq!(popovers.click(at(t, 2150)), Click::Nothing);
    assert_eq!(popovers.click(at(t, 2300)), Click::Nothing);
    assert_eq!(popovers.click(at(t, 4000)), Click::Open(1));
}

#[test]
fn the_click_that_took_the_focus_away_does_not_reopen() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    assert_eq!(popovers.click(t), Click::Open(0));
    popovers.report(shown(0, 150, at(t, 150)));
    popovers.report(Report::Exited {
        id: 0,
        at: at(t, 3000),
        shown: true,
    });
    assert_eq!(popovers.click(at(t, 3100)), Click::Nothing);
    assert_eq!(popovers.click(at(t, 6000)), Click::Open(1));
}

#[test]
fn a_late_report_of_an_old_popover_does_not_close_the_new_one() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    popovers.click(t);
    popovers.click(at(t, 1000));
    assert_eq!(popovers.click(at(t, 2000)), Click::Open(1));
    popovers.report(Report::Exited {
        id: 0,
        at: at(t, 2100),
        shown: true,
    });
    assert_eq!(popovers.click(at(t, 4000)), Click::Close);
}

#[test]
fn two_slow_openings_in_a_row_hand_over_to_the_native_menu() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    assert_eq!(
        popovers.report(shown(0, LATE, t)),
        Some(Slow::Late(Duration::from_millis(LATE)))
    );
    assert!(!popovers.native(t));
    popovers.report(shown(1, LATE, t));
    assert!(popovers.native(t));
}

#[test]
fn a_quick_opening_resets_the_count() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    popovers.report(shown(0, LATE, t));
    assert_eq!(popovers.report(shown(1, 120, t)), None);
    popovers.report(shown(2, LATE, t));
    assert!(!popovers.native(t));
}

#[test]
fn popovers_that_never_show_count_as_slow() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    let crashed = |id| Report::Exited {
        id,
        at: t,
        shown: false,
    };
    assert_eq!(popovers.report(crashed(0)), Some(Slow::NeverShown));
    assert!(!popovers.native(t));
    popovers.report(crashed(1));
    assert!(popovers.native(t));
}

fn monitor(x: f64, y: f64, width: f64, height: f64, scale: f64) -> Monitor {
    Monitor {
        frame: Rect {
            x,
            y,
            width,
            height,
        },
        scale,
    }
}

fn icon(x: f64, y: f64, side: f64) -> Rect {
    Rect {
        x,
        y,
        width: side,
        height: side,
    }
}

#[test]
fn the_icon_takes_the_scale_of_its_screen() {
    let screens = [
        monitor(0., 0., 3840., 2160., 2.),
        monitor(3840., 0., 1920., 1080., 1.),
    ];
    assert_eq!(
        anchor(icon(3000., 2100., 48.), &screens),
        icon(1500., 1050., 24.)
    );
    assert_eq!(
        anchor(icon(5700., 1050., 24.), &screens),
        icon(5700., 1050., 24.)
    );
    assert_eq!(anchor(icon(-100., 0., 24.), &screens), icon(-100., 0., 24.));
}

/// Les popovers lancés, avec un script pour exécutable.
#[cfg(unix)]
mod launched {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;

    use super::*;
    use crate::inbox::{self, Inbox};
    use tdj_platform::popover::Anchor;

    /// Écrire un script pendant qu'un autre test lance un processus le
    /// rendrait inexécutable un instant (ETXTBSY) : un test à la fois.
    static FORKS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Un faux popover : écrit `line` après `delay`, note ses arguments,
    /// puis attend la fermeture de son entrée.
    fn fake(dir: &tempfile::TempDir, delay: &str, line: &str) -> PathBuf {
        let exe = dir.path().join("popover");
        let args = dir.path().join("args");
        let script = format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\nsleep {delay}\necho {line}\ncat > /dev/null\n",
            args.display()
        );
        fs::write(&exe, script).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        exe
    }

    fn next(inbox: &Inbox<Event>) -> Report {
        match inbox.wait(Duration::from_secs(5)) {
            Some(Event::Report(report)) => report,
            other => panic!("attendu : un rapport, reçu {other:?}"),
        }
    }

    #[test]
    fn a_launched_popover_reports_and_closes_with_its_input() {
        let _forks = FORKS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let exe = fake(&dir, "0", SHOWN);
        let (doorbell, inbox) = inbox::channel(|| {});
        let mut launcher = Launcher::new(Some(exe), doorbell);
        let args = PopoverArgs {
            anchor: Some(Anchor::Desktop(icon(1500., 1044., 24.))),
            playing: false,
        };
        let t = Instant::now();
        launcher.click(args, t);
        assert!(matches!(next(&inbox), Report::Shown { id: 0, .. }));
        let written = fs::read_to_string(dir.path().join("args")).unwrap();
        assert_eq!(written.trim(), "--popover --anchor 1500,1044,24,24");
        launcher.click(args, t + Duration::from_secs(2));
        assert!(matches!(
            next(&inbox),
            Report::Exited {
                id: 0,
                shown: true,
                ..
            }
        ));
    }

    #[test]
    fn a_popover_that_never_says_shown_counts_as_failed() {
        let _forks = FORKS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let exe = fake(&dir, "0", "autre-chose");
        let (doorbell, inbox) = inbox::channel(|| {});
        let mut launcher = Launcher::new(Some(exe), doorbell);
        let t = Instant::now();
        launcher.click(PopoverArgs::default(), t);
        launcher.click(PopoverArgs::default(), t + Duration::from_secs(2));
        let report = next(&inbox);
        assert!(matches!(report, Report::Exited { shown: false, .. }));
        launcher.report(report);
        assert!(!launcher.native());
    }
}

/// Une app introuvable ne laisse pas le clic principal sans effet : le menu
/// natif le prend d'emblée, et ne le rend pas au bout d'une heure.
#[test]
fn an_app_that_cannot_be_found_leaves_the_click_to_the_native_menu() {
    let (doorbell, _inbox) = crate::inbox::channel(|| {});
    let launcher = Launcher::new(None, doorbell);
    assert!(launcher.native());
}

#[test]
fn the_popover_gets_another_chance_an_hour_after_the_last_slow_opening() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    popovers.report(shown(0, LATE, t));
    popovers.report(shown(1, LATE, t));
    assert!(popovers.native(t + RETRY_AFTER - Duration::from_secs(1)));
    let retry = t + RETRY_AFTER;
    assert!(
        !popovers.native(retry),
        "une heure plus tard, le popover est retenté"
    );
    // Encore lent : une heure de plus avec le menu natif.
    popovers.report(shown(2, LATE, retry));
    assert!(popovers.native(retry + RETRY_AFTER - Duration::from_secs(1)));
    assert!(!popovers.native(retry + RETRY_AFTER));
    // Rapide cette fois : le popover reste.
    popovers.report(shown(3, 120, retry + RETRY_AFTER));
    assert!(!popovers.native(retry + RETRY_AFTER));
}

/// L'heure part de la dernière ouverture lente, pas de la fermeture du
/// popover qui l'a été.
#[test]
fn closing_a_slow_popover_does_not_restart_the_hour() {
    let t = Instant::now();
    let mut popovers = Popovers::default();
    popovers.report(shown(0, LATE, t));
    popovers.report(shown(1, LATE, t));
    popovers.report(Report::Exited {
        id: 1,
        at: t + Duration::from_secs(30 * 60),
        shown: true,
    });
    assert!(!popovers.native(t + RETRY_AFTER));
}
