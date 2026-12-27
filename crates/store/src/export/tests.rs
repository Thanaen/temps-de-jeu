use jiff::civil::date;
use rusqlite::params;
use serde_json::Value;
use tdj_core::model::SessionId;
use tdj_core::protocol::NotGameTarget;

use super::*;
use crate::test_history::*;

/// Les sessions exportées : jeu, jour, minutes actives.
fn sessions(export: &Export) -> Vec<(&str, &str, i64)> {
    let names = export.names();
    export
        .sessions
        .iter()
        .map(|s| {
            (
                names[&s.game_id],
                s.local_date.as_str(),
                s.active_ms / 60_000,
            )
        })
        .collect()
}

/// L'identifiant de la session du jeu `game` jouée le jour `day`.
fn session_of(history: &History, game: GameId, day: &str) -> SessionId {
    SessionId(
        history
            .store
            .connection()
            .query_row(
                "SELECT id FROM session WHERE origin_game_id = ?1 AND local_date = ?2",
                params![game.0, day],
                |row| row.get(0),
            )
            .unwrap(),
    )
}

fn paris_now() -> jiff::ZonedDateTime {
    date(2026, 12, 7)
        .at(10, 0, 0, 0)
        .in_tz("Europe/Paris")
        .unwrap()
}

#[test]
fn every_counted_session_is_exported_oldest_first_under_its_game() {
    let history = history();
    let export = history.read.export().unwrap();
    assert_eq!(
        sessions(&export),
        [
            ("Astérie", "2026-11-24", 180),
            ("Astérie", "2026-11-28", 60),
            ("Astérie", "2026-11-30", 60),
            ("Prototype Lumen", "2026-12-03", 30),
            ("Orbite basse", "2026-12-04", 60),
            ("Astérie", "2026-12-04", 120),
        ]
    );
    // Le même temps que l'onglet Jeux, jeu par jeu.
    for game in history.read.library().unwrap() {
        let exported: i64 = export
            .sessions
            .iter()
            .filter(|s| s.game_id == game.id)
            .map(|s| s.active_ms)
            .sum();
        assert_eq!(exported as u128, game.active.as_millis(), "{}", game.name);
    }
}

#[test]
fn a_merged_game_is_exported_under_the_game_that_absorbed_it() {
    let mut history = history();
    history
        .store
        .merge_games(history.prototype, history.asterie)
        .unwrap();
    let export = history.read.export().unwrap();
    let names: Vec<_> = export.games.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Astérie", "Orbite basse"]);
    assert!(sessions(&export).contains(&("Astérie", "2026-12-03", 30)));
    // Les identifiants du jeu absorbé restent, sous le jeu qui l'affiche.
    let asterie = &export.games[0];
    assert_eq!(
        asterie.sources,
        [
            ("steam".to_owned(), "1".to_owned()),
            ("steam".to_owned(), "3".to_owned())
        ]
    );
}

#[test]
fn what_awaits_erasure_and_unrecognized_programs_are_not_exported() {
    let mut history = history();
    let deleted = session_of(&history, history.orbite, "2026-12-04");
    history.store.delete_session(deleted, SATURDAY).unwrap();
    history
        .store
        .delete_game(history.prototype, SATURDAY)
        .unwrap();
    let unknown = history
        .store
        .find_or_create_program("inconnu", "inconnu", None)
        .unwrap()
        .id;
    history.session(unknown, "2026-12-04", SATURDAY - 2 * HOUR, 0, HOUR);
    let export = history.read.export().unwrap();
    let names: Vec<_> = export.games.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Astérie", "Orbite basse"]);
    assert_eq!(
        sessions(&export),
        [
            ("Astérie", "2026-11-24", 180),
            ("Astérie", "2026-11-28", 60),
            ("Astérie", "2026-11-30", 60),
            ("Astérie", "2026-12-04", 120),
        ]
    );
}

#[test]
fn prior_time_of_merged_games_adds_up_per_launcher() {
    let mut history = history();
    for (game, minutes) in [(history.asterie, 60), (history.prototype, 30)] {
        history.sql(
            "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
             VALUES (?1, 'steam', ?2, ?3)",
            params![game.0, minutes * 60_000, SATURDAY + game.0],
        );
    }
    history
        .store
        .merge_games(history.prototype, history.asterie)
        .unwrap();
    let export = history.read.export().unwrap();
    assert_eq!(
        export.prior_time,
        [ExportedPriorTime {
            game_id: history.asterie,
            launcher: "steam".into(),
            total_ms: 90 * 60_000,
            imported_at: Timestamp::from_millisecond(SATURDAY + history.prototype.0).unwrap(),
        }]
    );
}

#[test]
fn csv_files_open_in_a_spreadsheet() {
    let history = history();
    // Un nom à protéger : virgule, guillemets, et une formule en tête.
    history.sql(
        "UPDATE game SET custom_name = ?2 WHERE id = ?1",
        params![history.orbite.0, "=Orbite, \"basse\""],
    );
    // Une session à l'heure de Paris (UTC+1).
    history.sql(
        "UPDATE session SET utc_offset_min = 60, launched_ms = 3601999,
                            ended_at = started_at + 3601999
         WHERE origin_game_id = ?1",
        params![history.orbite.0],
    );
    history.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
         VALUES (?1, 'gog', 7200000, ?2)",
        params![history.asterie.0, SATURDAY],
    );
    let export = history.read.export().unwrap();
    let csv = export.sessions_csv();
    let lines: Vec<_> = csv.split("\r\n").collect();
    assert_eq!(
        lines[0],
        "\u{feff}game,start,end,local_date,active_seconds,launched_seconds,detection,precision"
    );
    assert_eq!(
        lines[5],
        "\"'=Orbite, \"\"basse\"\"\",2026-12-04T19:00:00+01:00,2026-12-04T20:00:01+01:00,\
         2026-12-04,3600,3601,catalog,full"
    );
    assert_eq!(
        lines.len(),
        8,
        "six sessions, l'en-tête et la fin de ligne finale"
    );
    assert_eq!(lines[7], "");
    let paris = paris_now();
    assert_eq!(
        export.prior_time_csv(paris.time_zone()),
        "\u{feff}game,launcher,total_seconds,imported_at\r\n\
         Astérie,gog,7200,2026-12-05T01:00:00+01:00\r\n"
    );
}

#[test]
fn json_reads_back_as_the_contract_says() {
    let history = history();
    history.sql(
        "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
         VALUES (?1, 'steam', 151200000, ?2)",
        params![history.asterie.0, SATURDAY],
    );
    let export = history.read.export().unwrap();
    let json: Value = serde_json::from_str(&export.json(&paris_now())).unwrap();
    assert_eq!(json["format"], "temps-de-jeu-export");
    assert_eq!(json["version"], 1);
    assert_eq!(json["exported_at"], "2026-12-07T10:00:00+01:00");
    assert_eq!(
        json["games"][0],
        serde_json::json!({
            "id": history.asterie.0,
            "name": "Astérie",
            "sources": [{"launcher": "steam", "external_id": "1"}],
        })
    );
    assert_eq!(json["sessions"].as_array().unwrap().len(), 6);
    assert_eq!(
        json["sessions"][0],
        serde_json::json!({
            "game_id": history.asterie.0,
            "start": "2026-11-24T22:00:00+00:00",
            "end": "2026-11-25T01:00:00+00:00",
            "local_date": "2026-11-24",
            "active_seconds": 10800,
            "launched_seconds": 10800,
            "detection": "catalog",
            "precision": "full",
            "friends": [],
        })
    );
    assert_eq!(
        json["prior_time"],
        serde_json::json!([{
            "game_id": history.asterie.0,
            "launcher": "steam",
            "total_seconds": 151200,
            "imported_at": "2026-12-05T01:00:00+01:00",
        }])
    );
}

#[test]
fn an_empty_database_has_nothing_to_export() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    drop(crate::Store::open(&path).unwrap());
    let read = ReadStore::open(&path).unwrap();
    assert!(!read.has_export().unwrap());
    let export = read.export().unwrap();
    assert!(export.is_empty());
    assert_eq!(
        export.sessions_csv(),
        "\u{feff}game,start,end,local_date,active_seconds,launched_seconds,detection,precision\r\n"
    );
}

#[test]
fn there_is_something_to_export_while_a_game_is_visible() {
    let mut history = history();
    assert!(history.read.has_export().unwrap());
    for game in [history.asterie, history.orbite, history.prototype] {
        history.store.delete_game(game, SATURDAY).unwrap();
    }
    assert!(!history.read.has_export().unwrap());
    assert!(history.read.export().unwrap().is_empty());
}

/// Le jeu qui en a absorbé un autre attend d'être effacé (son programme
/// vient d'être écarté) : les sessions du jeu absorbé, comptées sous lui,
/// attendent avec lui. Aucune ligne de l'export ne cite un jeu absent.
#[test]
fn nothing_is_exported_under_a_game_that_awaits_erasure() {
    let mut history = history();
    history
        .store
        .merge_games(history.prototype, history.asterie)
        .unwrap();
    let program = history
        .store
        .find_or_create_program(&format!("exe-{}", history.asterie.0), "exe", None)
        .unwrap()
        .id;
    history
        .store
        .dismiss(
            NotGameTarget::Program {
                program_id: program,
            },
            SATURDAY,
        )
        .unwrap();
    let export = history.read.export().unwrap();
    let games: Vec<_> = export.games.iter().map(|g| g.id).collect();
    assert_eq!(games, [history.orbite]);
    assert!(export.sessions.iter().all(|s| s.game_id == history.orbite));
    assert!(
        export
            .prior_time
            .iter()
            .all(|p| p.game_id == history.orbite)
    );
    assert!(!export.sessions_csv().contains("\r\n,"));
}

/// Un tableur en français coupe au point-virgule : un champ qui en contient
/// un est entre guillemets, pour qu'aucune formule n'y commence une cellule.
#[test]
fn a_semicolon_stays_inside_its_field() {
    assert_eq!(csv_field("x;=1+1"), "\"x;=1+1\"");
    assert_eq!(csv_field("Astérie"), "Astérie");
}
