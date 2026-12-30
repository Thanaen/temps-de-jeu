use jiff::civil::date;
use rusqlite::params;
use tdj_core::identity::Title;
use tdj_core::model::{Launcher, SourceKind};

use super::*;
use crate::counted::COUNTED_FROM;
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

/// Le temps et la dernière session de chaque jeu sont ceux de ses sessions
/// comptées (`COUNTED_FROM`, comme l'accueil et la fiche), y compris quand
/// un jeu fusionné, une session ou un jeu attend d'être effacé.
#[test]
fn the_library_adds_up_the_counted_sessions() {
    let mut history = history();
    let potager = imported(&mut history, "Potager", 0);
    let ruche = imported(&mut history, "Ruche", 0);
    let program = |game: GameId| {
        history
            .store
            .find_or_create_program(&format!("exe-{}", game.0), "exe", Some(game))
            .unwrap()
            .id
    };
    let (potager_exe, ruche_exe) = (program(potager), program(ruche));
    history.session(potager_exe, "2026-12-05", SATURDAY + 2 * HOUR, 60, HOUR);
    history.session(ruche_exe, "2026-12-05", SATURDAY + 3 * HOUR, 0, 2 * HOUR);
    // Le prototype et la ruche sont fusionnés dans Orbite basse ; la ruche
    // attend d'être effacée, comme une session d'Astérie.
    history.sql(
        "UPDATE game SET merged_into = ?1 WHERE id IN (?2, ?3)",
        params![history.orbite.0, history.prototype.0, ruche.0],
    );
    history.sql(
        "UPDATE game SET purge_after = 9 WHERE id = ?1",
        params![ruche.0],
    );
    history.sql(
        "UPDATE session SET purge_after = 9
         WHERE id = (SELECT MAX(id) FROM session WHERE origin_game_id = ?1)",
        params![history.asterie.0],
    );
    // Une session sans jeu d'origine ne compte pour personne.
    history.sql(
        "UPDATE session SET origin_game_id = NULL
         WHERE id = (SELECT MIN(id) FROM session WHERE origin_game_id = ?1)",
        params![history.asterie.0],
    );
    // Avec un seul MAX, SQLite prend le décalage dans la ligne du maximum.
    let expected: HashMap<GameId, (Duration, Option<(i64, i64)>)> = {
        let mut statement = history
            .read
            .conn
            .prepare(&format!(
                "SELECT t.id, SUM(s.active_ms), MAX(s.started_at), s.utc_offset_min
                 {COUNTED_FROM} GROUP BY t.id"
            ))
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    GameId(row.get(0)?),
                    (millis(row.get(1)?), Some((row.get(2)?, row.get(3)?))),
                ))
            })
            .unwrap()
            .map(|row| row.unwrap())
            .collect()
    };
    let games = history.read.library().unwrap();
    let mut ids: Vec<GameId> = games.iter().map(|g| g.id).collect();
    ids.sort();
    assert_eq!(ids, [history.asterie, history.orbite, potager]);
    for game in &games {
        let shown = (
            game.active,
            game.last_session.map(|l| {
                let at = l.at.as_millisecond();
                let wall = jiff::tz::TimeZone::UTC
                    .to_timestamp(l.wall)
                    .unwrap()
                    .as_millisecond();
                (at, (wall - at) / 60_000)
            }),
        );
        let counted = expected.get(&game.id).copied().unwrap_or_default();
        assert_eq!(shown, counted, "{}", game.name);
    }
    let potager = games.iter().find(|g| g.id == potager).unwrap();
    assert_eq!(
        potager.last_session.map(|l| l.wall.to_string()),
        Some("2026-12-05T03:00:00".into())
    );
}

/// Garde-fou (docs/perf/bibliotheque.md) : la bibliothèque relit chaque
/// session comptée, mais sans jointure ni tri par jeu.
#[test]
fn the_library_reads_each_session_once() {
    let steps = |days| {
        let (_dir, mut read) = long_history(days);
        vm_steps(&mut read, |read| {
            assert_eq!(read.library().unwrap().len(), 2);
        })
    };
    // Une session par jour : 1 800 sessions de plus. 10 pas par session ;
    // 49 quand SQLite les joignait à leurs jeux et les triait par jeu.
    let (short, long) = (steps(200), steps(2000));
    let per_session = (long - short) / (2000 - 200);
    assert!(
        per_session <= 20,
        "{short} pas sur 200 jours, {long} sur 2 000 : {per_session} par session"
    );
}

/// Garde-fou : les sessions se lisent dans l'ordre de la table. Par l'index
/// du jeu d'origine, chaque ligne serait cherchée dans la table, ce que les
/// pas de SQLite ne comptent presque pas (7,7 ms au lieu de 1,5 ms sur dix
/// ans, docs/perf/bibliotheque.md).
#[test]
fn the_library_scans_the_sessions_in_table_order() {
    let (_dir, read) = long_history(200);
    let plan: Vec<String> = read
        .conn
        .prepare(&format!("EXPLAIN QUERY PLAN {SESSIONS_PLAYED}"))
        .unwrap()
        .query_map([], |row| row.get(3))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    assert_eq!(plan, ["SCAN session"]);
}
