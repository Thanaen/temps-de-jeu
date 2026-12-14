use jiff::civil::{Date, date};
use rusqlite::params;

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
    assert_eq!(asterie.launchers, [Launcher::Steam]);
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
fn days_follow_the_local_date_where_a_session_starts() {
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
}

#[test]
fn a_merged_game_brings_its_sessions_and_its_time_before_tracking() {
    let history = history();
    history.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
         VALUES (?1, 'steam', ?2, 0), (?3, 'steam', ?4, 0), (?3, 'gog', ?5, 0),
                (?3, 'itch', ?5, 0)",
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
    // Le temps importé n'entre pas dans le temps de jeu.
    assert_eq!(asterie.active, hours(7) + hours(1) / 2);
    // Dans l'ordre des launchers, comme la ligne sous le nom ; un launcher
    // que cette version ne connaît pas est laissé de côté.
    assert_eq!(
        asterie.before_tracking,
        [
            PriorTime {
                launcher: Launcher::Steam,
                total: hours(11)
            },
            PriorTime {
                launcher: Launcher::Gog,
                total: hours(2)
            },
        ]
    );
    // Le jeu fusionné n'a plus de fiche à lui.
    assert_eq!(history.read.game_detail(history.prototype).unwrap(), None);
}

/// « Séparer Prototype Lumen » vise le jeu absorbé par son identifiant, et
/// chaque session dit d'où elle vient.
#[test]
fn a_merged_game_is_named_with_its_id_and_each_session_keeps_its_origin() {
    let history = history();
    history.sql(
        "UPDATE game SET merged_into = ?2, custom_name = 'Lumen' WHERE id = ?1",
        params![history.prototype.0, history.asterie.0],
    );
    let asterie = detail(&history, history.asterie);
    assert_eq!(
        asterie.absorbed,
        [AbsorbedGame {
            id: history.prototype,
            name: "Lumen".into()
        }]
    );
    let mut origins: Vec<GameId> = asterie.sessions.iter().map(|s| s.origin).collect();
    origins.sort();
    origins.dedup();
    assert_eq!(origins, [history.asterie, history.prototype]);
    assert_eq!(
        asterie
            .sessions
            .iter()
            .filter(|s| s.origin == history.prototype)
            .count(),
        1
    );
    // Un autre jeu n'a rien absorbé, et ses sessions sont les siennes.
    let orbite = detail(&history, history.orbite);
    assert!(orbite.absorbed.is_empty());
    assert!(orbite.sessions.iter().all(|s| s.origin == history.orbite));
    // Un jeu absorbé qui attend sa suppression n'est plus à séparer.
    history.sql(
        "UPDATE game SET purge_after = 9 WHERE id = ?1",
        [history.prototype.0],
    );
    assert!(detail(&history, history.asterie).absorbed.is_empty());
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
fn a_game_known_only_from_its_launcher_has_no_session() {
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
    assert_eq!(prototype.first_session(), None);
    assert_eq!(
        prototype.before_tracking,
        [PriorTime {
            launcher: Launcher::Gog,
            total: Duration::from_secs(42 * 60)
        }]
    );
}

/// « Ce n'est pas un jeu » n'est proposé qu'à un jeu qui a un programme à
/// écarter : un jeu connu de son seul launcher n'en a pas.
#[test]
fn a_game_has_programs_until_they_are_all_dismissed() {
    let mut history = history();
    assert!(detail(&history, history.asterie).has_programs);
    let imported = history
        .store
        .game_for_title(
            &tdj_core::identity::Title {
                name: "Potager".into(),
                source: tdj_core::model::SourceKind::Launcher(Launcher::Gog),
                external_id: "potager".into(),
            },
            0,
        )
        .unwrap();
    assert!(!detail(&history, imported).has_programs);
    // Les programmes d'un jeu fusionné dans le sien comptent.
    history.sql(
        "UPDATE program SET state = 'dismissed' WHERE game_id = ?1",
        [history.asterie.0],
    );
    assert!(!detail(&history, history.asterie).has_programs);
    history.sql(
        "UPDATE game SET merged_into = ?2 WHERE id = ?1",
        params![history.prototype.0, history.asterie.0],
    );
    assert!(detail(&history, history.asterie).has_programs);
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

/// Garde-fou des agrégats (docs/perf/agregats.md) : la fiche d'un jeu ne lit
/// que ses sessions, pas celles des autres jeux de l'historique.
#[test]
fn a_game_page_reads_only_its_own_sessions() {
    let steps = |days| {
        let (_dir, mut read) = long_history(days);
        vm_steps(&mut read, |read| {
            let detail = read.game_detail(GameId(1)).unwrap().unwrap();
            assert_eq!(detail.sessions.len(), 10);
        })
    };
    let (short, long) = (steps(200), steps(2000));
    assert!(
        long < short * 2,
        "{short} pas sur 200 jours, {long} sur 2 000"
    );
}

/// Un jeu dont tous les programmes attendent « Ce n'est pas un jeu » n'a
/// plus de fiche, comme un jeu supprimé : toute correction le refuserait.
#[test]
fn a_game_marked_not_a_game_has_no_sheet() {
    let mut history = history();
    history
        .store
        .dismiss(
            tdj_core::protocol::NotGameTarget::Game {
                game_id: history.asterie,
            },
            0,
        )
        .unwrap();
    assert_eq!(history.read.game_detail(history.asterie).unwrap(), None);
    assert!(history.read.game_detail(history.orbite).unwrap().is_some());
}
