use jiff::civil::date;
use rusqlite::params;
use tdj_core::platform::Weekday;

use super::*;
use crate::test_history::*;

fn detail(history: &History, game: GameId) -> GameDetail {
    history.read.game_detail(game).unwrap().unwrap()
}

/// Heure murale de début et temps actif en minutes, de la plus récente à la
/// plus ancienne.
fn sessions(detail: &GameDetail) -> Vec<(String, u64)> {
    detail
        .sessions
        .iter()
        .map(|s| (s.started.to_string(), s.active.as_secs() / 60))
        .collect()
}

#[test]
fn the_sheet_sums_every_counted_session_of_the_game() {
    let history = history();
    let asterie = detail(&history, history.asterie);

    assert_eq!(asterie.name, "Astérie");
    assert_eq!(
        sessions(&asterie),
        [
            ("2026-12-04T20:00:00".to_string(), 120),
            ("2026-11-30T21:00:00".to_string(), 60),
            ("2026-11-28T09:00:00".to_string(), 60),
            ("2026-11-24T22:00:00".to_string(), 180),
        ]
    );
    assert_eq!(asterie.active, hours(7));
    assert_eq!(asterie.launched, hours(7));
    assert_eq!(asterie.average(), Some(hours(7) / 4));
    assert_eq!(
        asterie.first_session().map(|s| s.started.date()),
        Some(date(2026, 11, 24))
    );
    assert_eq!(
        asterie.last_session().map(|s| s.started.date()),
        Some(date(2026, 12, 4))
    );
    assert!(asterie.before_tracking.is_empty());
}

#[test]
fn days_and_weeks_follow_the_local_date_where_a_session_starts() {
    let history = history();
    // Commencée le 1er décembre à 23 h, finie le 2 : comptée le 1er (FR-054).
    history.play(
        history.asterie,
        "2026-12-01",
        -4 * 24 * HOUR + 23 * HOUR,
        0,
        2 * HOUR,
    );
    let asterie = detail(&history, history.asterie);

    let days: Vec<(Date, u64)> = asterie
        .days
        .iter()
        .map(|d| (d.date, d.active.as_secs() / 60))
        .collect();
    assert_eq!(
        days,
        [
            (date(2026, 11, 24), 180),
            (date(2026, 11, 28), 60),
            (date(2026, 11, 30), 60),
            (date(2026, 12, 1), 120),
            (date(2026, 12, 4), 120),
        ]
    );
    let weeks: Vec<(Date, u64)> = asterie
        .weeks(Weekday::Monday)
        .iter()
        .map(|w| (w.week.first(), w.active.as_secs() / 60))
        .collect();
    assert_eq!(
        weeks,
        [(date(2026, 11, 23), 240), (date(2026, 11, 30), 300)]
    );
}

#[test]
fn a_merged_game_brings_its_sessions_and_its_time_before_tracking() {
    let history = history();
    history.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
         VALUES (?1, 'steam', ?2, 0), (?3, 'steam', ?4, 0), (?3, 'gog', ?5, 0)",
        params![
            history.asterie.0,
            10 * HOUR,
            history.prototype.0,
            HOUR,
            2 * HOUR
        ],
    );
    history.sql(
        "UPDATE game SET merged_into = ?2 WHERE id = ?1",
        params![history.prototype.0, history.asterie.0],
    );
    let asterie = detail(&history, history.asterie);

    assert_eq!(asterie.sessions.len(), 5);
    assert_eq!(asterie.active, hours(7) + hours(1) / 2);
    assert_eq!(
        asterie.before_tracking,
        [
            PriorTime {
                launcher: Launcher::Gog,
                total: hours(2)
            },
            PriorTime {
                launcher: Launcher::Steam,
                total: hours(11)
            },
        ]
    );
    // Le temps importé n'entre ni dans le temps de jeu ni dans la moyenne.
    assert_eq!(asterie.average(), Some((hours(7) + hours(1) / 2) / 5));
    // Le jeu fusionné n'a plus de fiche à lui.
    assert_eq!(history.read.game_detail(history.prototype).unwrap(), None);
}

#[test]
fn nothing_being_deleted_is_shown() {
    let history = history();
    history.sql(
        "UPDATE session SET purge_after = 9 WHERE local_date = '2026-12-04'",
        [],
    );
    assert_eq!(detail(&history, history.asterie).sessions.len(), 3);

    history.sql(
        "UPDATE game SET purge_after = 9 WHERE id = ?1",
        [history.asterie.0],
    );
    assert_eq!(history.read.game_detail(history.asterie).unwrap(), None);
    assert_eq!(history.read.game_detail(GameId(999)).unwrap(), None);
}

#[test]
fn a_game_known_only_from_its_launcher_has_no_session_and_no_average() {
    let history = history();
    let game = history.prototype;
    history.sql(
        "UPDATE session SET purge_after = 9 WHERE local_date = '2026-12-03'",
        [],
    );
    history.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
         VALUES (?1, 'gog', ?2, 0)",
        params![game.0, 42 * 60_000],
    );
    let prototype = detail(&history, game);

    assert!(prototype.sessions.is_empty());
    assert!(prototype.days.is_empty());
    assert_eq!(prototype.active, Duration::ZERO);
    assert_eq!(prototype.average(), None);
    assert_eq!(prototype.first_session(), None);
    assert_eq!(
        prototype.before_tracking,
        [PriorTime {
            launcher: Launcher::Gog,
            total: Duration::from_secs(42 * 60)
        }]
    );
}

#[test]
fn an_open_session_is_marked_with_its_last_checkpoint() {
    let history = history();
    history.sql(
        "UPDATE session SET is_open = 1 WHERE local_date = '2026-12-04' AND origin_game_id = ?1",
        [history.asterie.0],
    );
    let asterie = detail(&history, history.asterie);
    let open: Vec<bool> = asterie.sessions.iter().map(|s| s.is_open).collect();
    assert_eq!(open, [true, false, false, false]);
}
