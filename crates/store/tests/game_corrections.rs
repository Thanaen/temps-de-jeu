//! T065 : renommer un jeu (FR-022), fusionner et séparer (FR-025),
//! supprimer une session (FR-023) ou un jeu (FR-026), annulables pendant
//! 8 secondes puis purgés.

mod common;

use std::time::Duration;

use common::{DAY, DELAY, Fixture, NOW, minutes, refused};
use jiff::civil::{Date, DateTime, date};
use tdj_core::identity::Title;
use tdj_core::model::{GameId, Launcher, ProgramId, SessionId, SourceKind};
use tdj_core::platform::Weekday;
use tdj_core::protocol::NotGameTarget;
use tdj_core::stats::{Period, PeriodKind};
use tdj_store::{GameName, HistoryDetail, Refused};

fn day() -> Date {
    date(2025, 12, 6)
}

fn noon() -> DateTime {
    day().at(12, 0, 0, 0)
}

/// Les jeux de l'onglet Jeux : nom et temps.
fn library(f: &Fixture) -> Vec<(String, Duration)> {
    let mut games: Vec<_> = f
        .read()
        .library()
        .unwrap()
        .into_iter()
        .map(|g| (g.name, g.active))
        .collect();
    games.sort();
    games
}

/// Le nom du jeu dans chacun des écrans qui l'affichent : Jeux, fiche,
/// sessions du jour et jeux de la période dans l'Historique, jeux du jour et
/// de la semaine sur l'accueil, jeu en cours.
fn names_everywhere(f: &Fixture, game: GameId) -> Vec<String> {
    let read = f.read();
    let library = read.library().unwrap();
    let detail = read.game_detail(game).unwrap().unwrap();
    let period = Period::containing(PeriodKind::Week, day(), Weekday::Monday);
    let sessions = read
        .history_period(period, noon(), HistoryDetail::Day(day()))
        .unwrap()
        .sessions;
    let totals = read
        .history_period(period, noon(), HistoryDetail::Games)
        .unwrap()
        .games;
    let week = read.week_stats(noon(), Weekday::Monday).unwrap();
    let live = f.store.game_name(game).unwrap().unwrap();
    vec![
        library.into_iter().find(|g| g.id == game).unwrap().name,
        detail.name,
        sessions.into_iter().find(|s| s.game == game).unwrap().name,
        totals.into_iter().find(|g| g.id == game).unwrap().name,
        week.today_games
            .into_iter()
            .find(|g| g.id == game)
            .unwrap()
            .name,
        week.week_games
            .into_iter()
            .find(|g| g.id == game)
            .unwrap()
            .name,
        live.name,
    ]
}

#[test]
fn a_renamed_game_shows_its_new_name_everywhere() {
    let mut f = Fixture::new();
    let game = f.game("hades.exe");
    let program = f.program("c:/jeux/hades/hades.exe", Some(game));
    f.played(program, 30);
    assert_eq!(names_everywhere(&f, game), vec!["hades.exe"; 7]);

    f.store.rename_game(game, "  Hades II ").unwrap();
    assert_eq!(names_everywhere(&f, game), vec!["Hades II"; 7]);

    // Un nom vide rend le nom détecté (contracts/ipc.md).
    f.store.rename_game(game, "   ").unwrap();
    assert_eq!(names_everywhere(&f, game), vec!["hades.exe"; 7]);
}

#[test]
fn renaming_a_missing_merged_or_deleted_game_is_refused() {
    let mut f = Fixture::new();
    let hades = f.game("Hades");
    let other = f.game("Hades Epic");
    assert_eq!(
        refused(f.store.rename_game(GameId(999), "X")),
        Refused::NotFound
    );
    f.store.merge_games(other, hades).unwrap();
    assert_eq!(refused(f.store.rename_game(other, "X")), Refused::Invalid);
    f.store.delete_game(hades, NOW).unwrap();
    assert_eq!(refused(f.store.rename_game(hades, "X")), Refused::NotFound);
}

#[test]
fn a_merge_adds_up_the_sessions_and_a_split_gives_each_back() {
    let mut f = Fixture::new();
    let asterie = f.game("Astérie");
    let lumen = f.game("Prototype Lumen");
    let a = f.program("c:/jeux/asterie.exe", Some(asterie));
    let l = f.program("c:/jeux/lumen.exe", Some(lumen));
    f.played(a, 20);
    f.played(a, 30);
    f.played(l, 50);
    f.store.rename_game(lumen, "Lumen").unwrap();

    f.store.merge_games(lumen, asterie).unwrap();
    // Un seul jeu, qui cumule leurs sessions ; il trouve aussi l'absorbé par
    // son nom.
    assert_eq!(library(&f), [("Astérie".to_owned(), minutes(100))]);
    let games = f.read().library().unwrap();
    let absorbed: Vec<_> = games[0]
        .absorbed
        .iter()
        .map(|g| (g.id, g.name.as_str()))
        .collect();
    assert_eq!(absorbed, [(lumen, "Lumen")]);
    let detail = f.read().game_detail(asterie).unwrap().unwrap();
    assert_eq!((detail.sessions.len(), detail.active), (3, minutes(100)));
    assert_eq!(f.counted(lumen), None);
    assert_eq!(
        f.store.game_name(lumen).unwrap(),
        Some(GameName {
            id: asterie,
            name: "Astérie".into()
        })
    );
    let week = f.read().week_stats(noon(), Weekday::Monday).unwrap();
    let week_games: Vec<_> = week.week_games.iter().map(|g| (g.id, g.active)).collect();
    assert_eq!(week_games, [(asterie, minutes(100))]);

    f.store.split_game(lumen).unwrap();
    // Chaque session retrouve son jeu d'origine, et Lumen son nom.
    assert_eq!(
        library(&f),
        [
            ("Astérie".to_owned(), minutes(50)),
            ("Lumen".to_owned(), minutes(50)),
        ]
    );
    let lumen_detail = f.read().game_detail(lumen).unwrap().unwrap();
    assert_eq!(lumen_detail.sessions.len(), 1);
    assert_eq!(
        f.read()
            .game_detail(asterie)
            .unwrap()
            .unwrap()
            .sessions
            .len(),
        2
    );
}

/// Un jeu qui en a absorbé un autre est fusionné à son tour : l'absorbé suit
/// (une seule profondeur, data-model.md), et chacun se sépare à part.
#[test]
fn merging_a_game_that_absorbed_another_takes_it_along() {
    let mut f = Fixture::new();
    let asterie = f.game("Astérie");
    let lumen = f.game("Lumen");
    let demo = f.game("Lumen Demo");
    let a = f.program("c:/jeux/asterie.exe", Some(asterie));
    let l = f.program("c:/jeux/lumen.exe", Some(lumen));
    let d = f.program("c:/jeux/lumen-demo.exe", Some(demo));
    f.played(a, 10);
    f.played(l, 20);
    f.played(d, 40);
    f.store.merge_games(demo, lumen).unwrap();
    assert_eq!(f.counted(lumen), Some(minutes(60)));

    f.store.merge_games(lumen, asterie).unwrap();
    assert_eq!(library(&f), [("Astérie".to_owned(), minutes(70))]);
    let mut absorbed: Vec<_> = f.read().library().unwrap()[0]
        .absorbed
        .iter()
        .map(|g| (g.id, g.name.clone()))
        .collect();
    absorbed.sort();
    assert_eq!(
        absorbed,
        [(lumen, "Lumen".into()), (demo, "Lumen Demo".into())]
    );

    // Séparer Lumen ne rend que Lumen : la démo reste dans Astérie.
    f.store.split_game(lumen).unwrap();
    assert_eq!(f.counted(lumen), Some(minutes(20)));
    assert_eq!(f.counted(asterie), Some(minutes(50)));
    f.store.split_game(demo).unwrap();
    assert_eq!(
        library(&f),
        [
            ("Astérie".to_owned(), minutes(10)),
            ("Lumen".to_owned(), minutes(20)),
            ("Lumen Demo".to_owned(), minutes(40)),
        ]
    );
}

#[test]
fn merges_and_splits_contrary_to_the_state_are_refused() {
    let mut f = Fixture::new();
    let asterie = f.game("Astérie");
    let lumen = f.game("Lumen");
    let celeste = f.game("Celeste");
    let missing = GameId(999);

    assert_eq!(
        refused(f.store.merge_games(asterie, asterie)),
        Refused::Invalid
    );
    assert_eq!(
        refused(f.store.merge_games(missing, asterie)),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.merge_games(asterie, missing)),
        Refused::NotFound
    );
    assert_eq!(refused(f.store.split_game(asterie)), Refused::Invalid);
    assert_eq!(refused(f.store.split_game(missing)), Refused::NotFound);

    f.store.merge_games(lumen, asterie).unwrap();
    // Ni vers un jeu fusionné, ni depuis : il ne s'affiche plus à son nom.
    assert_eq!(
        refused(f.store.merge_games(celeste, lumen)),
        Refused::Invalid
    );
    assert_eq!(
        refused(f.store.merge_games(lumen, celeste)),
        Refused::Invalid
    );

    // Un jeu qui attend sa suppression n'existe plus pour l'utilisateur.
    f.store.delete_game(celeste, NOW).unwrap();
    assert_eq!(
        refused(f.store.merge_games(celeste, asterie)),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.merge_games(asterie, celeste)),
        Refused::NotFound
    );
    f.store.delete_game(asterie, NOW).unwrap();
    assert_eq!(refused(f.store.split_game(lumen)), Refused::NotFound);
}

#[test]
fn a_deleted_session_leaves_the_stats_and_comes_back_on_undo() {
    let mut f = Fixture::new();
    let game = f.game("Hades");
    let program = f.program("c:/jeux/hades.exe", Some(game));
    f.played(program, 20);
    let wrong = f.played(program, 30);

    let erasure = f.store.delete_session(wrong, NOW).unwrap();
    assert_eq!(erasure.until, NOW + DELAY);
    assert_eq!(f.counted(game), Some(minutes(20)));
    assert_eq!(f.store.today_active_ms(DAY).unwrap(), 20 * 60_000);

    assert!(f.store.undo_erasure(&erasure).unwrap());
    assert_eq!(f.counted(game), Some(minutes(50)));
    assert!(f.store.purge_expired(NOW + DELAY).unwrap().is_empty());
    // Un jeton ne sert qu'une fois.
    assert!(!f.store.undo_erasure(&erasure).unwrap());
}

#[test]
fn a_deleted_session_is_erased_at_the_deadline() {
    let mut f = Fixture::new();
    let game = f.game("Hades");
    let program = f.program("c:/jeux/hades.exe", Some(game));
    f.played(program, 20);
    let wrong = f.played(program, 30);
    let erasure = f.store.delete_session(wrong, NOW).unwrap();

    assert!(f.store.purge_expired(NOW + DELAY - 1).unwrap().is_empty());
    let report = f.store.purge_expired(NOW + DELAY).unwrap();
    assert_eq!(report.sessions, 1);
    assert_eq!(f.count("SELECT COUNT(*) FROM session"), 1);
    // Le jeu et son programme restent.
    assert_eq!(f.counted(game), Some(minutes(20)));
    assert_eq!(f.count("SELECT COUNT(*) FROM program"), 1);
    assert!(!f.store.undo_erasure(&erasure).unwrap());
}

#[test]
fn deleting_a_missing_open_or_already_deleted_session_is_refused() {
    let mut f = Fixture::new();
    let game = f.game("Hades");
    let program = f.program("c:/jeux/hades.exe", Some(game));
    let closed = f.played(program, 20);
    let open = f.open(program);
    assert_eq!(
        refused(f.store.delete_session(SessionId(999), NOW)),
        Refused::NotFound
    );
    assert_eq!(refused(f.store.delete_session(open, NOW)), Refused::Invalid);
    // Une session qui attend d'être effacée n'existe plus pour
    // l'utilisateur.
    f.store.delete_session(closed, NOW).unwrap();
    assert_eq!(
        refused(f.store.delete_session(closed, NOW)),
        Refused::NotFound
    );
}

/// Les sessions et les programmes d'un jeu supprimé partent avec lui à
/// l'échéance : ils n'existent plus pour les corrections.
#[test]
fn the_sessions_and_programs_of_a_deleted_game_are_not_found() {
    let mut f = Fixture::new();
    let game = f.game("Hades");
    let program = f.program("c:/jeux/hades.exe", Some(game));
    let session = f.played(program, 20);
    f.store.delete_game(game, NOW).unwrap();
    assert_eq!(
        refused(f.store.delete_session(session, NOW)),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.dismiss(
            NotGameTarget::Program {
                program_id: program
            },
            NOW
        )),
        Refused::NotFound
    );
}

/// Seul « Séparer » vise un jeu fusionné.
#[test]
fn corrections_aimed_at_a_merged_game_are_refused() {
    let mut f = Fixture::new();
    let Merged { asterie, lumen, .. } = merged(&mut f);
    let unrecognized = f
        .store
        .find_or_create_program("c:/jeux/trap.exe", "trap", None)
        .unwrap()
        .id;
    assert_eq!(
        refused(f.store.dismiss(NotGameTarget::Game { game_id: lumen }, NOW)),
        Refused::Invalid
    );
    assert_eq!(
        refused(f.store.mark_game(unrecognized, Some(lumen), NOW)),
        Refused::Invalid
    );
    f.store.mark_game(unrecognized, Some(asterie), NOW).unwrap();
}

/// Un jeu dont tous les programmes sont écartés disparaît avec eux à
/// l'échéance : le renommer ou y fusionner un jeu serait perdu.
#[test]
fn a_game_whose_programs_all_await_not_a_game_is_not_found() {
    let mut f = Fixture::new();
    let discord = f.game("Discord");
    let hades = f.game("Hades");
    let program = f.program("c:/discord.exe", Some(discord));
    f.played(program, 5);
    let target = NotGameTarget::Program {
        program_id: program,
    };
    let erasure = f.store.dismiss(target, NOW).unwrap();
    assert_eq!(
        refused(f.store.rename_game(discord, "X")),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.merge_games(hades, discord)),
        Refused::NotFound
    );
    assert_eq!(
        refused(f.store.merge_games(discord, hades)),
        Refused::NotFound
    );
    // Annulé, il redevient un jeu comme un autre.
    assert!(f.store.undo_erasure(&erasure).unwrap());
    f.store.rename_game(discord, "X").unwrap();
}

/// Astérie, qui a absorbé Lumen, avec temps antérieur et nom officiel ;
/// Celeste à côté.
struct Merged {
    asterie: GameId,
    lumen: GameId,
    celeste: GameId,
}

fn merged(f: &mut Fixture) -> Merged {
    let asterie = f.game("asterie.exe");
    let lumen = f.game("Lumen");
    let celeste = f.game("Celeste");
    let a = f.program("c:/jeux/asterie.exe", Some(asterie));
    let l = f.program("c:/jeux/lumen.exe", Some(lumen));
    let c = f.program("c:/jeux/celeste.exe", Some(celeste));
    f.played(a, 20);
    f.played(l, 30);
    f.played(c, 5);
    f.store.merge_games(lumen, asterie).unwrap();
    f.store
        .connection()
        .execute_batch(&format!(
            "INSERT INTO prior_time VALUES ({a}, 'steam', 3600000, 0);
             INSERT INTO game_metadata (game_id, official_name, cover_file, status, last_attempt_at)
                 VALUES ({a}, 'Astérie', NULL, 'fetched', 0);",
            a = asterie.0
        ))
        .unwrap();
    Merged {
        asterie,
        lumen,
        celeste,
    }
}

#[test]
fn a_deleted_game_leaves_at_once_and_comes_back_exactly_on_undo() {
    let mut f = Fixture::new();
    let Merged {
        asterie,
        lumen,
        celeste,
    } = merged(&mut f);
    let before = library(&f);

    let erasure = f.store.delete_game(asterie, NOW).unwrap();
    assert_eq!(erasure.until, NOW + DELAY);
    assert_eq!(library(&f), [("Celeste".to_owned(), minutes(5))]);
    assert_eq!(f.counted(asterie), None);
    assert_eq!(f.store.today_active_ms(DAY).unwrap(), 5 * 60_000);
    // Plus le jeu en cours.
    assert_eq!(f.store.game_name(asterie).unwrap(), None);
    assert_eq!(f.store.game_name(lumen).unwrap(), None);
    assert!(f.store.game_name(celeste).unwrap().is_some());

    assert!(f.store.undo_erasure(&erasure).unwrap());
    assert_eq!(library(&f), before);
    let detail = f.read().game_detail(asterie).unwrap().unwrap();
    assert_eq!(
        (detail.active, detail.before_tracking.len()),
        (minutes(50), 1)
    );
    // Lumen reste fusionné : il se sépare encore.
    f.store.split_game(lumen).unwrap();
    assert_eq!(f.counted(lumen), Some(minutes(30)));
    assert!(f.store.purge_expired(NOW + DELAY).unwrap().is_empty());
}

#[test]
fn a_deleted_game_is_erased_with_its_history_and_detected_again() {
    let mut f = Fixture::new();
    let Merged {
        asterie,
        lumen,
        celeste,
    } = merged(&mut f);
    let running = f.open(f.program("c:/jeux/asterie.exe", Some(asterie)));
    let erasure = f.store.delete_game(asterie, NOW).unwrap();
    // Une session ouverte pendant le délai suit le jeu.
    let late = f.open(f.program("c:/jeux/lumen.exe", Some(lumen)));

    assert!(f.store.purge_expired(NOW + DELAY - 1).unwrap().is_empty());
    let mut report = f.store.purge_expired(NOW + DELAY).unwrap();
    report.deleted_identities.sort();
    assert_eq!(report.games, 2);
    assert_eq!(
        report.deleted_identities,
        ["c:/jeux/asterie.exe", "c:/jeux/lumen.exe"]
    );
    assert_eq!(report.sessions, 4, "{running:?} et {late:?} compris");
    for table in ["game", "game_source", "prior_time", "game_metadata"] {
        let n = f.count(&format!(
            "SELECT COUNT(*) FROM {table} WHERE {} IN ({}, {})",
            if table == "game" { "id" } else { "game_id" },
            asterie.0,
            lumen.0
        ));
        assert_eq!(n, 0, "{table}");
    }
    assert_eq!(library(&f), [("Celeste".to_owned(), minutes(5))]);
    assert_eq!(f.counted(celeste), Some(minutes(5)));
    assert!(!f.store.undo_erasure(&erasure).unwrap());

    // Relancé, il est détecté de nouveau : un nouveau jeu, sans son passé.
    let again = f.game("asterie.exe");
    assert_ne!(again, asterie);
    let program = f.program("c:/jeux/asterie.exe", Some(again));
    f.played(program, 1);
    assert_eq!(f.counted(again), Some(minutes(1)));
}

#[test]
fn deleting_a_missing_merged_or_already_deleted_game_is_refused() {
    let mut f = Fixture::new();
    let Merged { asterie, lumen, .. } = merged(&mut f);
    assert_eq!(
        refused(f.store.delete_game(GameId(999), NOW)),
        Refused::NotFound
    );
    // Un jeu fusionné part avec celui qui l'a absorbé, ou se sépare d'abord.
    assert_eq!(refused(f.store.delete_game(lumen, NOW)), Refused::Invalid);
    f.store.delete_game(asterie, NOW).unwrap();
    assert_eq!(
        refused(f.store.delete_game(asterie, NOW)),
        Refused::NotFound
    );
}

/// Un jeu qui n'a que du temps antérieur se supprime aussi (« Ce n'est pas
/// un jeu » n'a pas de programme à écarter).
#[test]
fn a_game_with_only_prior_time_can_be_deleted() {
    let mut f = Fixture::new();
    let game = f.game("Celeste");
    f.store
        .connection()
        .execute(
            "INSERT INTO prior_time VALUES (?1, 'steam', 3600000, 0)",
            [game.0],
        )
        .unwrap();
    f.store.delete_game(game, NOW).unwrap();
    assert!(library(&f).is_empty());
    f.store.purge_expired(NOW + DELAY).unwrap();
    assert_eq!(f.count("SELECT COUNT(*) FROM game"), 0);
}

/// Potager, importé d'un launcher avec son temps antérieur et sans
/// programme à lui, où Cœur de pierre, détecté, a été fusionné ; Celeste à
/// côté.
struct Garden {
    potager: GameId,
    coeur: GameId,
}

fn garden(f: &mut Fixture) -> Garden {
    let potager = f
        .store
        .game_for_title(
            &Title {
                name: "Potager".into(),
                source: SourceKind::Launcher(Launcher::Gog),
                external_id: "potager".into(),
            },
            NOW - 86_400_000,
        )
        .unwrap();
    f.store
        .connection()
        .execute(
            "INSERT INTO prior_time VALUES (?1, 'gog', 3600000, 0)",
            [potager.0],
        )
        .unwrap();
    let coeur = f.game("Cœur de pierre");
    let program = f.program("c:/jeux/coeur.exe", Some(coeur));
    f.played(program, 20);
    let celeste = f.game("Celeste");
    let program = f.program("c:/jeux/celeste.exe", Some(celeste));
    f.played(program, 5);
    f.store.merge_games(coeur, potager).unwrap();
    Garden { potager, coeur }
}

/// « Ce n'est pas un jeu » sur un jeu qui n'a de programmes que ceux des
/// jeux fusionnés dans le sien : il part aussitôt avec eux, comme un jeu
/// supprimé, l'annulation le rend tel quel, et la purge l'efface.
#[test]
fn not_a_game_on_a_merge_target_without_programs_of_its_own_takes_it_away() {
    let mut f = Fixture::new();
    let Garden { potager, coeur } = garden(&mut f);
    let before = library(&f);

    let erasure = f
        .store
        .dismiss(NotGameTarget::Game { game_id: potager }, NOW)
        .unwrap();
    assert_eq!(library(&f), [("Celeste".to_owned(), minutes(5))]);
    assert_eq!(f.counted(potager), None);
    assert_eq!(
        refused(f.store.rename_game(potager, "X")),
        Refused::NotFound
    );

    assert!(f.store.undo_erasure(&erasure).unwrap());
    assert_eq!(library(&f), before);
    let detail = f.read().game_detail(potager).unwrap().unwrap();
    assert_eq!(
        (detail.active, detail.absorbed.len(), detail.has_programs),
        (minutes(20), 1, true)
    );

    f.store
        .dismiss(NotGameTarget::Game { game_id: potager }, NOW)
        .unwrap();
    f.store.purge_expired(NOW + DELAY).unwrap();
    let left = f.count(&format!(
        "SELECT COUNT(*) FROM game WHERE id IN ({}, {})",
        potager.0, coeur.0
    ));
    assert_eq!(left, 0);
    assert_eq!(library(&f), [("Celeste".to_owned(), minutes(5))]);
}

/// Un jeu fusionné dont le programme est écarté attend d'être effacé : la
/// fiche du jeu qui l'a absorbé et Jeux ne proposent plus de le séparer.
#[test]
fn a_merged_game_awaiting_erasure_is_no_longer_absorbed() {
    let mut f = Fixture::new();
    let Merged { asterie, .. } = merged(&mut f);
    let lumen_program = f.count("SELECT id FROM program WHERE identity = 'c:/jeux/lumen.exe'");
    f.store
        .dismiss(
            NotGameTarget::Program {
                program_id: ProgramId(lumen_program),
            },
            NOW,
        )
        .unwrap();
    let read = f.read();
    assert_eq!(read.game_detail(asterie).unwrap().unwrap().absorbed, []);
    let listed = read.library().unwrap();
    let game = listed.iter().find(|g| g.id == asterie).unwrap();
    assert_eq!(game.absorbed, []);
}
