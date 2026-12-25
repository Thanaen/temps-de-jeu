use tdj_core::identity::Title;
use tdj_core::model::{Launcher, SourceKind};

use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).unwrap();
    (dir, store)
}

fn steam_kind() -> SourceKind {
    SourceKind::Launcher(Launcher::Steam)
}

fn title(name: &str, source: SourceKind, external_id: &str) -> Title {
    Title {
        name: name.into(),
        source,
        external_id: external_id.into(),
    }
}

fn new_session(program_id: ProgramId, started_at_ms: i64) -> NewSession<'static> {
    NewSession {
        program_id,
        started_at_ms,
        local_date: "2026-12-07",
        utc_offset_min: 60,
        detection: Detection::Launcher(Launcher::Steam),
        precision: Precision::Full,
    }
}

fn progress(ended_at_ms: i64, active_ms: i64, launched_ms: i64) -> SessionProgress {
    SessionProgress {
        ended_at_ms,
        active_ms,
        launched_ms,
        precision: Precision::Full,
    }
}

#[test]
fn same_source_gives_same_game() {
    let (_dir, mut store) = store();
    let steam = SourceKind::Launcher(Launcher::Steam);
    let a = store
        .game_for_title(&title("Hades", steam, "1145360"), 1)
        .unwrap();
    let b = store
        .game_for_title(&title("Renommé", steam, "1145360"), 2)
        .unwrap();
    let other = store
        .game_for_title(&title("Autre", SourceKind::Catalog, "1145360"), 3)
        .unwrap();
    assert_eq!(a, b);
    assert_ne!(a, other);
}

#[test]
fn a_title_seen_by_two_sources_is_one_game() {
    let (_dir, mut store) = store();
    let steam = store
        .game_for_title(&title("ELDEN RING™", steam_kind(), "1245620"), 1)
        .unwrap();
    // Même source et même identifiant : le même jeu, quel que soit le nom.
    assert_eq!(
        store
            .game_for_title(&title("Autre nom", steam_kind(), "1245620"), 2)
            .unwrap(),
        steam
    );
    // Une autre source, même nom : rattaché, et le lien est écrit.
    let catalog = title("Elden Ring", SourceKind::Catalog, "elden-ring");
    assert_eq!(store.game_for_title(&catalog, 3).unwrap(), steam);
    let links: i64 = store
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM game_source WHERE game_id = ?1",
            [steam.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(links, 2);
    // Le lien tient : l'identifiant suffit désormais.
    let renamed = title("Renommé", SourceKind::Catalog, "elden-ring");
    assert_eq!(store.game_for_title(&renamed, 4).unwrap(), steam);
    // Un autre titre est un autre jeu.
    let other = store
        .game_for_title(&title("Hades", steam_kind(), "1145360"), 5)
        .unwrap();
    assert_ne!(other, steam);
}

#[test]
fn a_game_being_deleted_or_merged_is_not_joined_by_name() {
    let (_dir, mut store) = store();
    let gone = store
        .game_for_title(&title("Hades", steam_kind(), "1"), 1)
        .unwrap();
    store
        .connection()
        .execute("UPDATE game SET purge_after = 9 WHERE id = ?1", [gone.0])
        .unwrap();
    let again = store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 2)
        .unwrap();
    assert_ne!(again, gone);
}

#[test]
fn promotion_turns_an_unrecognized_program_into_a_game() {
    let (_dir, mut store) = store();
    let game = store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 0)
        .unwrap();
    let program = store
        .find_or_create_program("/jeux/hades.exe", "hades", None)
        .unwrap();
    let session = store.open_session(&new_session(program.id, 1_000)).unwrap();
    store
        .close_session(session, &progress(2_000, 500, 1_000))
        .unwrap();
    let origin = |store: &Store| -> Option<i64> {
        store
            .connection()
            .query_row(
                "SELECT origin_game_id FROM session WHERE id = ?1",
                [session.0],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(origin(&store), None);

    assert!(store.promote_to_game(program.id, game).unwrap());
    let promoted = store.program("/jeux/hades.exe").unwrap().unwrap();
    assert_eq!(promoted.state, ProgramState::Game);
    assert_eq!(promoted.game_id, Some(game));
    assert!(!promoted.decided_by_user);
    assert_eq!(origin(&store), Some(game.0));
    // Déjà un jeu : plus rien à promouvoir.
    assert!(!store.promote_to_game(program.id, game).unwrap());
}

#[test]
fn excluded_unrecognized_programs_are_forgotten_with_their_sessions() {
    let (_dir, mut store) = store();
    let game = store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 0)
        .unwrap();
    let program = |identity: &str, game: Option<GameId>, sessions: i64| {
        let id = store
            .find_or_create_program(identity, identity, game)
            .unwrap()
            .id;
        for i in 0..sessions {
            store.open_session(&new_session(id, i)).unwrap();
        }
        id
    };
    program("c:/windows/lockapp.exe", None, 2);
    program("c:/jeux/trap.exe", None, 1);
    program("c:/windows/played.exe", Some(game), 1);
    // Non reconnu mais tranché par l'utilisateur : jamais touché.
    let decided = program("c:/windows/decided.exe", None, 0);
    store
        .connection()
        .execute(
            "UPDATE program SET decided_by_user = 1 WHERE id = ?1",
            [decided.0],
        )
        .unwrap();
    let excluded = |identity: &str| identity.starts_with("c:/windows/");

    assert_eq!(store.forget_excluded(excluded).unwrap(), 1);
    assert!(store.program("c:/windows/lockapp.exe").unwrap().is_none());
    for kept in [
        "c:/jeux/trap.exe",
        "c:/windows/played.exe",
        "c:/windows/decided.exe",
    ] {
        assert!(store.program(kept).unwrap().is_some(), "{kept}");
    }
    let sessions: i64 = store
        .connection()
        .query_row("SELECT COUNT(*) FROM session", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sessions, 2);
    // Une seconde fois, rien de plus.
    assert_eq!(store.forget_excluded(excluded).unwrap(), 0);
}

#[test]
fn promotion_never_touches_a_user_decision_or_a_dismissed_program() {
    let (_dir, mut store) = store();
    let game = store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 0)
        .unwrap();
    let program = |identity: &str, state: &str, by_user: bool| {
        let id = store
            .find_or_create_program(identity, identity, None)
            .unwrap()
            .id;
        store
            .connection()
            .execute(
                "UPDATE program SET state = ?2, decided_by_user = ?3 WHERE id = ?1",
                params![id.0, state, by_user],
            )
            .unwrap();
        id
    };
    let dismissed = program("/a", "dismissed", true);
    let dismissed_by_rule = program("/b", "dismissed", false);
    // Non reconnu mais tranché : « pas encore », choisi par l'utilisateur.
    let decided = program("/c", "unrecognized", true);
    for id in [dismissed, dismissed_by_rule, decided] {
        assert!(!store.promote_to_game(id, game).unwrap());
    }
    let states: Vec<(String, Option<i64>)> = store
        .connection()
        .prepare("SELECT state, game_id FROM program ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        states,
        [
            ("dismissed".into(), None),
            ("dismissed".into(), None),
            ("unrecognized".into(), None)
        ]
    );
}

#[test]
fn known_games_carry_all_their_sources() {
    let (_dir, mut store) = store();
    let hades = store
        .game_for_title(&title("Hades", steam_kind(), "1"), 0)
        .unwrap();
    store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 1)
        .unwrap();
    let bare = store.conn.execute(
        "INSERT INTO game (detected_name, created_at) VALUES ('Sans source', 2)",
        [],
    );
    bare.unwrap();
    let tx = store.conn.transaction().unwrap();
    let mut games = known_games(&tx).unwrap();
    games.sort_by_key(|game| game.id.0);
    assert_eq!(games.len(), 2);
    assert_eq!(games[0].id, hades);
    assert_eq!(games[0].sources.len(), 2);
    assert!(games[1].sources.is_empty());
}

#[test]
fn known_program_is_returned_unchanged() {
    let (_dir, mut store) = store();
    let game = store
        .game_for_title(&title("osu!", SourceKind::Catalog, "osu"), 1)
        .unwrap();
    let first = store
        .find_or_create_program("c:/osu!/osu!.exe", "osu!.exe", None)
        .unwrap();
    assert_eq!(first.state, ProgramState::Unrecognized);
    // Une détection plus tardive ne réécrit pas l'état connu.
    let again = store
        .find_or_create_program("c:/osu!/osu!.exe", "osu!.exe", Some(game))
        .unwrap();
    assert_eq!(again, first);

    let as_game = store
        .find_or_create_program("steam:1145360", "Hades.exe", Some(game))
        .unwrap();
    assert_eq!(as_game.state, ProgramState::Game);
    assert_eq!(as_game.game_id, Some(game));
}

#[test]
fn session_lifecycle() {
    let (_dir, mut store) = store();
    let game = store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 0)
        .unwrap();
    let program = store
        .find_or_create_program("steam:1145360", "Hades.exe", Some(game))
        .unwrap();
    let id = store.open_session(&new_session(program.id, 1_000)).unwrap();

    store
        .checkpoint_session(id, &progress(61_000, 50_000, 60_000))
        .unwrap();
    store
        .close_session(id, &progress(91_000, 70_000, 90_000))
        .unwrap();
    let row: (i64, i64, i64, bool, Option<i64>) = store
        .connection()
        .query_row(
            "SELECT ended_at, active_ms, launched_ms, is_open, origin_game_id FROM session WHERE id = ?1",
            [id.0],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(row, (91_000, 70_000, 90_000, false, Some(game.0)));

    // Une session close ne bouge plus.
    let err = store
        .checkpoint_session(id, &progress(120_000, 0, 0))
        .unwrap_err();
    assert!(matches!(err, Error::SessionNotOpen(s) if s == id));
}

#[test]
fn wall_clock_stepping_back_keeps_measured_durations() {
    let (_dir, store) = store();
    let program = store
        .find_or_create_program("/opt/x/x.bin", "x.bin", None)
        .unwrap();
    let id = store
        .open_session(&new_session(program.id, 3_600_000))
        .unwrap();
    // L'horloge murale a reculé d'une heure ; les durées, monotones, non.
    store
        .checkpoint_session(id, &progress(60_000, 90_000, 120_000))
        .unwrap();
    let row: (i64, i64, i64) = store
        .connection()
        .query_row(
            "SELECT ended_at, active_ms, launched_ms FROM session WHERE id = ?1",
            [id.0],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(row, (3_600_000, 90_000, 120_000));
}

#[test]
fn unrecognized_session_has_no_origin_game() {
    let (_dir, store) = store();
    let program = store
        .find_or_create_program("/opt/x/x.bin", "x.bin", None)
        .unwrap();
    let id = store.open_session(&new_session(program.id, 0)).unwrap();
    let origin: Option<i64> = store
        .connection()
        .query_row(
            "SELECT origin_game_id FROM session WHERE id = ?1",
            [id.0],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(origin, None);
}

#[test]
fn session_for_unknown_program_is_refused() {
    let (_dir, store) = store();
    let err = store
        .open_session(&new_session(ProgramId(42), 0))
        .unwrap_err();
    assert!(matches!(err, Error::UnknownProgram(ProgramId(42))));
}

#[test]
fn open_sessions_are_closed_at_their_last_checkpoint() {
    let (_dir, store) = store();
    let program = store
        .find_or_create_program("/opt/x/x.bin", "x.bin", None)
        .unwrap();
    let open = store.open_session(&new_session(program.id, 0)).unwrap();
    store
        .checkpoint_session(open, &progress(60_000, 30_000, 60_000))
        .unwrap();
    let closed = store
        .open_session(&new_session(program.id, 100_000))
        .unwrap();
    store
        .close_session(closed, &progress(110_000, 1_000, 10_000))
        .unwrap();

    assert_eq!(store.close_open_sessions().unwrap(), 1);
    assert_eq!(store.close_open_sessions().unwrap(), 0);
    let (ended_at, is_open): (i64, bool) = store
        .connection()
        .query_row(
            "SELECT ended_at, is_open FROM session WHERE id = ?1",
            [open.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((ended_at, is_open), (60_000, false));
}

/// Garde-fou des écritures du suivi (docs/perf/ecritures-du-suivi.md) : un
/// point de contrôle, chaque minute de jeu, ajoute une seule trame au journal.
#[test]
fn a_checkpoint_adds_a_single_wal_frame() {
    let (_dir, store) = store();
    let program = store
        .find_or_create_program("/opt/x/x.bin", "x.bin", None)
        .unwrap();
    let id = store.open_session(&new_session(program.id, 1_000)).unwrap();
    // (bloqué, trames dans le journal, trames recopiées dans la base)
    let wal_checkpoint = |mode: &str| -> (i64, i64, i64) {
        store
            .connection()
            .query_row(&format!("PRAGMA wal_checkpoint({mode})"), [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap()
    };
    assert_eq!(wal_checkpoint("TRUNCATE"), (0, 0, 0));

    store
        .checkpoint_session(id, &progress(61_000, 50_000, 60_000))
        .unwrap();

    assert_eq!(wal_checkpoint("PASSIVE").1, 1, "une trame par point");
}

fn prior(launcher: Launcher, id: &str, minutes: u64) -> tdj_core::launcher::PriorPlaytime {
    tdj_core::launcher::PriorPlaytime {
        launcher,
        external_id: id.into(),
        total: std::time::Duration::from_secs(minutes * 60),
    }
}

/// Joue `minutes` minutes sur un programme, sessions détectées par
/// `detection`.
fn play(store: &mut Store, program: ProgramId, detection: Detection, minutes: i64) {
    let session = NewSession {
        detection,
        ..new_session(program, 1_000)
    };
    let id = store.open_session(&session).unwrap();
    let ms = minutes * 60_000;
    store
        .close_session(id, &progress(1_000 + ms, ms, ms))
        .unwrap();
}

fn prior_rows(store: &Store) -> Vec<(String, String, i64)> {
    store
        .conn
        .prepare(
            "SELECT g.detected_name, p.launcher, p.total_ms FROM prior_time p
             JOIN game g ON g.id = p.game_id ORDER BY g.detected_name, p.launcher",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[test]
fn prior_time_joins_the_game_of_its_title_and_is_marked_once() {
    let (_dir, mut store) = store();
    let hades = store
        .game_for_title(&title("Hades", steam_kind(), "1145360"), 0)
        .unwrap();
    assert!(!store.prior_time_imported().unwrap());
    let times = [
        ("Hades".to_owned(), prior(Launcher::Steam, "1145360", 90)),
        ("Hades".to_owned(), prior(Launcher::Gog, "1207664663", 30)),
        ("Celeste".to_owned(), prior(Launcher::Steam, "504230", 600)),
    ];
    store.import_prior_time(&times, &[], 5).unwrap();
    assert!(store.prior_time_imported().unwrap());
    let expected = vec![
        ("Celeste".to_owned(), "steam".to_owned(), 36_000_000),
        ("Hades".to_owned(), "gog".to_owned(), 1_800_000),
        ("Hades".to_owned(), "steam".to_owned(), 5_400_000),
    ];
    assert_eq!(prior_rows(&store), expected);
    // Le GOG de Hades a rejoint le jeu déjà connu par son nom.
    let games: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM game", [], |r| r.get(0))
        .unwrap();
    assert_eq!(games, 2);
    let gog: i64 = store
        .conn
        .query_row(
            "SELECT game_id FROM prior_time WHERE launcher = 'gog'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(GameId(gog), hades);

    // Déjà fait : un second appel ne change rien.
    let later = [("Hades".to_owned(), prior(Launcher::Steam, "1145360", 900))];
    store.import_prior_time(&later, &[], 9).unwrap();
    assert_eq!(prior_rows(&store), expected);
    assert_eq!(
        store
            .app_state("prior_time_imported_at")
            .unwrap()
            .as_deref(),
        Some("5")
    );
}

/// Un launcher illisible au premier import (sa base verrouillée) reste à
/// importer : les autres sont faits, lui seul est repris plus tard.
#[test]
fn a_launcher_unreadable_at_import_stays_pending_alone() {
    let (_dir, mut store) = store();
    assert_eq!(
        store.prior_time_to_read().unwrap(),
        Some(Launcher::ALL.to_vec())
    );
    let steam = [("Hades".to_owned(), prior(Launcher::Steam, "1145360", 90))];
    store
        .import_prior_time(&steam, &[Launcher::Gog], 5)
        .unwrap();
    assert!(!store.prior_time_imported().unwrap());
    assert_eq!(
        store.prior_time_to_read().unwrap(),
        Some(vec![Launcher::Gog])
    );
    let gog = [("Celeste".to_owned(), prior(Launcher::Gog, "1207664663", 30))];
    store.import_prior_time(&gog, &[], 9).unwrap();
    assert!(store.prior_time_imported().unwrap());
    assert_eq!(store.prior_time_to_read().unwrap(), None);
    assert_eq!(
        prior_rows(&store),
        [
            ("Celeste".to_owned(), "gog".to_owned(), 1_800_000),
            ("Hades".to_owned(), "steam".to_owned(), 5_400_000),
        ]
    );
}

#[test]
fn an_import_with_nothing_still_marks_it_done() {
    let (_dir, mut store) = store();
    store.import_prior_time(&[], &[], 7).unwrap();
    assert!(store.prior_time_imported().unwrap());
    assert!(prior_rows(&store).is_empty());
}

/// Une installation d'avant l'import : les heures que Temps de Jeu a déjà
/// mesurées par Steam sont dans le total de Steam, et en sont retirées.
#[test]
fn prior_time_leaves_out_what_was_already_measured_through_that_launcher() {
    let (_dir, mut store) = store();
    let hades = store
        .game_for_title(&title("Hades", steam_kind(), "1145360"), 0)
        .unwrap();
    let program = store
        .find_or_create_program("steam:1145360", "Hades", Some(hades))
        .unwrap();
    let id = store.open_session(&new_session(program.id, 1_000)).unwrap();
    // Vingt minutes de jeu ouvert, dont dix actives.
    store
        .close_session(id, &progress(1_201_000, 600_000, 1_200_000))
        .unwrap();
    let times = [
        ("Hades".to_owned(), prior(Launcher::Steam, "1145360", 90)),
        ("Hades".to_owned(), prior(Launcher::Gog, "1207664663", 15)),
    ];
    store.import_prior_time(&times, &[], 5).unwrap();
    assert_eq!(
        prior_rows(&store),
        [
            ("Hades".to_owned(), "gog".to_owned(), 900_000),
            ("Hades".to_owned(), "steam".to_owned(), 4_200_000),
        ]
    );
}

/// Un programme vu avant que le catalogue ne connaisse son jeu, puis reconnu
/// par lui, et un programme que l'utilisateur a déclaré jeu : rien ne les
/// rattache à Steam. Le jeu n'a pas d'autre launcher (le catalogue et
/// l'ajout à la main n'en sont pas) : Steam a dû compter ce temps.
#[test]
fn prior_time_leaves_out_unattributed_sessions_of_a_single_launcher_game() {
    let (_dir, mut store) = store();
    let early = store
        .find_or_create_program("path:/games/hades/hades.exe", "Hades", None)
        .unwrap();
    play(&mut store, early.id, Detection::Heuristic, 10);
    let hades = store
        .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 0)
        .unwrap();
    assert!(store.promote_to_game(early.id, hades).unwrap());
    play(&mut store, early.id, Detection::Catalog, 5);
    let decided = store
        .find_or_create_program("path:/games/hades/launch.exe", "Hades", None)
        .unwrap();
    play(&mut store, decided.id, Detection::Heuristic, 5);
    // « C'est un jeu » : un jeu à son nom, de source « ajout à la main ».
    store.mark_game(decided.id, None, 0).unwrap();
    play(&mut store, decided.id, Detection::User, 5);
    store
        .import_prior_time(
            &[("Hades".to_owned(), prior(Launcher::Steam, "1145360", 90))],
            &[],
            5,
        )
        .unwrap();
    assert_eq!(
        prior_rows(&store),
        [("Hades".to_owned(), "steam".to_owned(), 65 * 60_000)]
    );
}

/// Deux launchers pour un même jeu : rien ne dit lequel a compté une session
/// sans launcher, elle n'est retirée d'aucun.
#[test]
fn prior_time_keeps_unattributed_sessions_of_a_game_with_two_launchers() {
    let (_dir, mut store) = store();
    let hades = store
        .game_for_title(&title("Hades", steam_kind(), "1145360"), 0)
        .unwrap();
    let program = store
        .find_or_create_program("path:/games/hades/hades.exe", "Hades", Some(hades))
        .unwrap();
    play(&mut store, program.id, Detection::User, 10);
    let times = [
        ("Hades".to_owned(), prior(Launcher::Steam, "1145360", 90)),
        ("Hades".to_owned(), prior(Launcher::Gog, "1207664663", 30)),
    ];
    store.import_prior_time(&times, &[], 5).unwrap();
    assert_eq!(
        prior_rows(&store),
        [
            ("Hades".to_owned(), "gog".to_owned(), 30 * 60_000),
            ("Hades".to_owned(), "steam".to_owned(), 90 * 60_000),
        ]
    );
}

#[test]
fn prior_time_all_measured_already_writes_nothing() {
    let (_dir, mut store) = store();
    let hades = store
        .game_for_title(&title("Hades", steam_kind(), "1145360"), 0)
        .unwrap();
    let program = store
        .find_or_create_program("steam:1145360", "Hades", Some(hades))
        .unwrap();
    let id = store.open_session(&new_session(program.id, 1_000)).unwrap();
    store
        .close_session(id, &progress(3_601_000, 3_000_000, 3_600_000))
        .unwrap();
    store
        .import_prior_time(
            &[("Hades".to_owned(), prior(Launcher::Steam, "1145360", 59))],
            &[],
            5,
        )
        .unwrap();
    assert!(prior_rows(&store).is_empty());
    assert!(store.prior_time_imported().unwrap());
}

#[test]
fn prior_time_titles_join_the_games_created_by_the_same_import() {
    let (_dir, mut store) = store();
    let times = [
        ("Prey".to_owned(), prior(Launcher::Steam, "1", 10)),
        ("Prey".to_owned(), prior(Launcher::Gog, "a", 20)),
        // Une même source distingue deux jeux du même nom.
        ("Prey".to_owned(), prior(Launcher::Steam, "2", 40)),
        // Le premier Prey a déjà son GOG : celui-ci rejoint le second.
        ("Prey".to_owned(), prior(Launcher::Gog, "b", 80)),
    ];
    store.import_prior_time(&times, &[], 5).unwrap();
    let game_of = |source: &str, id: &str| -> i64 {
        store
            .conn
            .query_row(
                "SELECT game_id FROM game_source WHERE launcher = ?1 AND external_id = ?2",
                [source, id],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(game_of("steam", "1"), game_of("gog", "a"));
    assert_ne!(game_of("steam", "1"), game_of("steam", "2"));
    assert_eq!(game_of("steam", "2"), game_of("gog", "b"));
    let games: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM game", [], |r| r.get(0))
        .unwrap();
    assert_eq!(games, 2);
}

/// Garde-fou de docs/perf/import-temps.md : chaque titre coûte le même
/// travail à SQLite, quel que soit le nombre de jeux déjà créés.
#[test]
fn prior_time_import_does_not_reread_the_games_for_each_title() {
    let steps = |count: usize| {
        let (_dir, mut store) = store();
        let times: Vec<_> = (0..count)
            .map(|i| {
                (
                    format!("Jeu {i}"),
                    prior(Launcher::Steam, &i.to_string(), 60),
                )
            })
            .collect();
        crate::test_history::vm_steps(&mut store, |store| {
            store.import_prior_time(&times, &[], 5).unwrap();
        })
    };
    let (short, long) = (steps(100), steps(400));
    assert!(
        long < short * 6,
        "{short} pas pour 100 titres, {long} pour 400"
    );
}
