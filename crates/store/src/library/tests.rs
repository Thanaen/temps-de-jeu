use jiff::civil::date;
use rusqlite::params;
use tdj_core::identity::Title;
use tdj_core::model::{Launcher, SourceKind};

use super::*;
use crate::test_history::*;

/// Ce que l'onglet Jeux montre d'un jeu : nom, temps en demi-heures, date et
/// heure de la dernière session, temps d'avant le suivi en minutes.
fn rows(games: &[LibraryGame]) -> Vec<(&str, u64, Option<String>, u64)> {
    games
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.active.as_secs() / 1_800,
                g.last_session.map(|last| last.wall.to_string()),
                g.before_tracking.as_secs() / 60,
            )
        })
        .collect()
}

/// La bibliothèque dans l'ordre choisi.
fn library(history: &History, order: LibraryOrder) -> Vec<LibraryGame> {
    let mut games = history.read.library().unwrap();
    order.sort(&mut games);
    games
}

/// Un jeu importé d'un launcher, jamais lancé depuis le début du suivi.
fn imported(history: &mut History, name: &str, minutes: i64) -> GameId {
    let game = history
        .store
        .game_for_title(
            &Title {
                name: name.into(),
                source: SourceKind::Launcher(Launcher::Gog),
                external_id: name.into(),
            },
            0,
        )
        .unwrap();
    history.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
         VALUES (?1, 'gog', ?2, 0)",
        params![game.0, minutes * 60_000],
    );
    game
}

#[test]
fn every_tracked_game_is_listed_from_the_most_played() {
    let mut history = history();
    imported(&mut history, "Potager", 210);
    assert_eq!(
        rows(&library(&history, LibraryOrder::Time)),
        [
            ("Astérie", 14, Some("2026-12-04T20:00:00".into()), 0),
            ("Orbite basse", 2, Some("2026-12-04T18:00:00".into()), 0),
            ("Prototype Lumen", 1, Some("2026-12-03T10:00:00".into()), 0),
            ("Potager", 0, None, 210),
        ]
    );
}

#[test]
fn the_last_session_order_puts_games_never_played_at_the_end() {
    let mut history = history();
    imported(&mut history, "Potager", 210);
    // Le prototype, joué le samedi 5 au matin, passe devant.
    history.play(history.prototype, "2026-12-05", 9 * HOUR, 0, HOUR / 2);
    let games = library(&history, LibraryOrder::LastSession);
    let names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        ["Prototype Lumen", "Astérie", "Orbite basse", "Potager"]
    );
}

#[test]
fn games_level_on_time_are_listed_by_name_without_case_or_accents() {
    let mut history = history();
    for name in ["oasis", "Zénith", "Écho", "Fable"] {
        imported(&mut history, name, 30);
    }
    let names = |games: &[LibraryGame]| -> Vec<String> {
        games[3..].iter().map(|g| g.name.clone()).collect()
    };
    for order in [LibraryOrder::Time, LibraryOrder::LastSession] {
        let games = library(&history, order);
        assert_eq!(
            names(&games),
            ["Écho", "Fable", "oasis", "Zénith"],
            "{order:?}"
        );
    }
}

#[test]
fn the_last_session_is_written_in_its_own_local_time() {
    let history = history();
    // Commencée le samedi 5 à 23 h 30 UTC, soit à 0 h 30 le dimanche à Paris.
    history.play(history.orbite, "2026-12-06", 23 * HOUR + HOUR / 2, 60, HOUR);
    let games = history.read.library().unwrap();
    let orbite = games.iter().find(|g| g.id == history.orbite).unwrap();
    assert_eq!(
        orbite.last_session.map(|last| last.wall),
        Some(date(2026, 12, 6).at(0, 30, 0, 0))
    );
}

#[test]
fn the_last_session_order_follows_real_time_across_time_zones() {
    let history = history();
    // Orbite à 20 h UTC depuis Tokyo (5 h le 6 à l'horloge), Astérie trois
    // heures plus tard depuis Paris (0 h le 6) : Astérie est la plus récente,
    // même si son heure murale est plus petite.
    history.play(history.orbite, "2026-12-05", 20 * HOUR, 540, HOUR / 2);
    history.play(history.asterie, "2026-12-05", 23 * HOUR, 60, HOUR / 2);
    let games = library(&history, LibraryOrder::LastSession);
    let first: Vec<_> = games[..2]
        .iter()
        .map(|g| (g.name.as_str(), g.last_session.unwrap().wall.to_string()))
        .collect();
    assert_eq!(
        first,
        [
            ("Astérie", "2026-12-06T00:00:00".to_string()),
            ("Orbite basse", "2026-12-06T05:00:00".to_string()),
        ]
    );
}

#[test]
fn a_merged_game_lends_its_time_and_its_name_to_the_game_it_joined() {
    let mut history = history();
    let potager = imported(&mut history, "Potager", 210);
    history.sql(
        "UPDATE game SET merged_into = ?2 WHERE id IN (?1, ?3)",
        params![history.prototype.0, history.orbite.0, potager.0],
    );
    let games = library(&history, LibraryOrder::Time);
    assert_eq!(
        rows(&games),
        [
            ("Astérie", 14, Some("2026-12-04T20:00:00".into()), 0),
            ("Orbite basse", 3, Some("2026-12-04T18:00:00".into()), 210),
        ]
    );
    assert_eq!(
        games[1].absorbed,
        [
            AbsorbedGame {
                id: history.prototype,
                name: "Prototype Lumen".into()
            },
            AbsorbedGame {
                id: potager,
                name: "Potager".into()
            },
        ]
    );
    assert!(games[0].absorbed.is_empty());
}

#[test]
fn the_name_chosen_by_the_user_wins_and_games_being_deleted_are_hidden() {
    let history = history();
    history.sql(
        "UPDATE game SET custom_name = 'Orbite' WHERE id = ?1",
        params![history.orbite.0],
    );
    history.sql(
        "UPDATE game SET purge_after = 9 WHERE id = ?1",
        params![history.prototype.0],
    );
    let names: Vec<_> = library(&history, LibraryOrder::Time)
        .into_iter()
        .map(|g| g.name)
        .collect();
    assert_eq!(names, ["Astérie", "Orbite"]);
}

#[test]
fn an_empty_base_has_an_empty_library() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    drop(crate::Store::open(&path).unwrap());
    assert!(
        ReadStore::open(&path)
            .unwrap()
            .library()
            .unwrap()
            .is_empty()
    );
}

/// « Ce n'est pas un jeu » sur un jeu : il quitte Jeux dès l'écart, pas à
/// l'échéance, et y revient si l'écart est annulé.
#[test]
fn a_game_marked_not_a_game_leaves_the_library_at_once() {
    let mut history = history();
    let erasure = history
        .store
        .dismiss(
            tdj_core::protocol::NotGameTarget::Game {
                game_id: history.prototype,
            },
            0,
        )
        .unwrap();
    let ids: Vec<GameId> = history
        .read
        .library()
        .unwrap()
        .iter()
        .map(|g| g.id)
        .collect();
    assert!(!ids.contains(&history.prototype), "{ids:?}");
    assert_eq!(ids.len(), 2);
    assert!(history.store.undo_erasure(&erasure).unwrap());
    let ids: Vec<GameId> = history
        .read
        .library()
        .unwrap()
        .iter()
        .map(|g| g.id)
        .collect();
    assert!(ids.contains(&history.prototype));
}

/// « Fusionner avec… » s'offre quand la bibliothèque a un autre jeu : ni un
/// jeu fusionné, ni un jeu qui attend sa suppression n'en est un.
#[test]
fn another_game_exists_exactly_when_the_library_lists_one() {
    let mut history = history();
    imported(&mut history, "Potager", 210);
    let games = library(&history, LibraryOrder::Time);
    let kept = games[0].id;
    for (index, other) in games[1..].iter().enumerate() {
        assert!(history.read.has_other_game(kept).unwrap());
        if index % 2 == 0 {
            history.store.merge_games(other.id, kept).unwrap();
        } else {
            history.store.delete_game(other.id, 0).unwrap();
        }
    }
    assert_eq!(history.read.library().unwrap().len(), 1);
    assert!(!history.read.has_other_game(kept).unwrap());
}
