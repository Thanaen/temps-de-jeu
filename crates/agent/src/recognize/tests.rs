use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::Launcher;
use tdj_core::testing::process;
use tdj_launchers::CatalogError;

use super::*;

const NOW: Timestamp = Timestamp(1_765_000_000_000);

/// Catalogue Steam dont on change le contenu en cours de route, et qui compte
/// ses lectures.
#[derive(Clone, Default)]
struct FakeSteam(Arc<Mutex<Vec<InstalledGame>>>, Arc<AtomicUsize>);

impl LauncherCatalog for FakeSteam {
    fn launcher(&self) -> Launcher {
        Launcher::Steam
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        self.1.fetch_add(1, Ordering::Relaxed);
        Ok(self.0.lock().unwrap().clone())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(Vec::new())
    }
}

fn hades_on_steam() -> InstalledGame {
    InstalledGame {
        launcher: Launcher::Steam,
        external_id: "1145360".into(),
        name: "Hades".into(),
        install_dirs: vec!["/jeux/steamapps/common/Hades".into()],
        executables: Vec::new(),
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    recognizer: Recognizer,
}

impl Fixture {
    fn new(catalogs: Vec<Box<dyn LauncherCatalog>>) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let recognizer = Recognizer::new(catalogs, Monotonic(Duration::ZERO));
        Fixture {
            _dir: dir,
            store,
            recognizer,
        }
    }

    fn key(&mut self, info: &ProcessInfo, fullscreen_for: Duration) -> Option<ProgramKey> {
        self.key_at(info, fullscreen_for, Duration::ZERO)
    }

    fn key_at(
        &mut self,
        info: &ProcessInfo,
        fullscreen_for: Duration,
        mono: Duration,
    ) -> Option<ProgramKey> {
        self.recognizer
            .key_for(&mut self.store, info, fullscreen_for, NOW, Monotonic(mono))
    }

    /// Un sondage de l'agent : l'échéance des catalogues, puis le programme.
    fn poll(
        &mut self,
        info: &ProcessInfo,
        fullscreen_for: Duration,
        secs: u64,
    ) -> Option<ProgramKey> {
        let mono = Duration::from_secs(secs);
        self.recognizer.refresh_if_due(Monotonic(mono));
        self.key_at(info, fullscreen_for, mono)
    }

    fn count(&self, table: &str) -> i64 {
        self.store
            .connection()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

const NO_FULLSCREEN: Duration = Duration::ZERO;
const LONG: Duration = Duration::from_secs(3 * 60);

#[test]
fn a_catalog_game_is_tracked_and_written_once() {
    let mut fx = Fixture::new(Vec::new());
    let hades = process(1, "C:/Jeux/Hades/Hades.exe");
    let key = fx.key(&hades, NO_FULLSCREEN).unwrap();
    assert_eq!(key, "c:/jeux/hades/hades.exe");
    let tracked = fx.recognizer.tracked(&key).unwrap().clone();
    assert_eq!(tracked.detection, Detection::Catalog);
    assert!(tracked.game.is_some());

    // Un second sondage ne réécrit rien.
    let changes = fx.store.total_changes();
    assert_eq!(fx.key(&hades, NO_FULLSCREEN), Some(key));
    assert_eq!(fx.store.total_changes(), changes);
    assert_eq!((fx.count("program"), fx.count("game")), (1, 1));
    let name: String = fx
        .store
        .connection()
        .query_row("SELECT display_name FROM program", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Hades");
}

#[test]
fn a_launcher_game_wins_over_the_catalog_and_keeps_one_game() {
    let steam = FakeSteam::default();
    steam.0.lock().unwrap().push(hades_on_steam());
    let mut fx = Fixture::new(vec![Box::new(steam)]);
    let mut under_steam = process(1, "/jeux/steamapps/common/Hades/Hades.exe");
    under_steam.steam_app_id = Some(1145360);
    let key = fx.key(&under_steam, NO_FULLSCREEN).unwrap();
    assert_eq!(key, "steam:1145360");
    let steam_game = fx.recognizer.tracked(&key).unwrap().clone();
    assert_eq!(steam_game.detection, Detection::Launcher(Launcher::Steam));

    // Le même jeu lancé hors de Steam rejoint le jeu Steam, par son nom.
    let copy = process(2, "C:/Copie/Hades.exe");
    let copy_key = fx.key(&copy, NO_FULLSCREEN).unwrap();
    assert_eq!(
        fx.recognizer.tracked(&copy_key).unwrap().game,
        steam_game.game
    );
    assert_eq!(fx.count("game"), 1);
    assert_eq!(fx.count("program"), 2);
}

#[test]
fn excluded_and_dismissed_programs_are_never_tracked() {
    let mut fx = Fixture::new(Vec::new());
    let chrome = process(1, "C:/Program Files/Google/Chrome/chrome.exe");
    assert_eq!(fx.key(&chrome, NO_FULLSCREEN), None);
    // Un navigateur reste écarté, même en plein écran depuis longtemps.
    assert_eq!(fx.key(&chrome, LONG), None);
    assert_eq!((fx.count("program"), fx.count("game")), (0, 0));

    let dismissed = fx
        .store
        .find_or_create_program("/opt/x/x.bin", "x", None)
        .unwrap();
    fx.store
        .connection()
        .execute(
            "UPDATE program SET state = 'dismissed' WHERE id = ?1",
            [dismissed.id.0],
        )
        .unwrap();
    // Même avec un indice de jeu, « pas un jeu » l'emporte.
    let mut wine = process(2, "/opt/x/x.bin");
    wine.runs_under_wine = true;
    assert_eq!(fx.key(&wine, LONG), None);
    assert_eq!(fx.count("program"), 1);
}

/// Proposé de nouveau par l'utilisateur, un programme que les listes
/// excluent depuis reste écarté : l'exclusion l'emporte.
#[test]
fn a_program_offered_again_that_the_lists_exclude_is_not_tracked() {
    let mut fx = Fixture::new(Vec::new());
    let chrome = process(1, "C:/Program Files/Google/Chrome/chrome.exe");
    let identity = program_identity(&chrome, |_| false);
    let program = fx
        .store
        .find_or_create_program(&identity, "chrome", None)
        .unwrap();
    fx.store
        .connection()
        .execute(
            "UPDATE program SET decided_by_user = 1 WHERE id = ?1",
            [program.id.0],
        )
        .unwrap();
    assert_eq!(fx.key(&chrome, LONG), None);
    assert_eq!(fx.count("session"), 0);
}

fn steam_game(fx: &mut Fixture) -> GameId {
    fx.store
        .game_for_title(
            &tdj_core::identity::Title {
                name: "Hades".into(),
                source: tdj_core::model::SourceKind::Launcher(Launcher::Steam),
                external_id: "1145360".into(),
            },
            0,
        )
        .unwrap()
}

/// Rangé dans un jeu sans l'utilisateur, un programme que les listes
/// excluent depuis n'est plus suivi : un gestionnaire de plantage qui
/// survit au jeu planté ferait durer sa session.
#[test]
fn a_game_program_the_lists_now_exclude_is_not_tracked() {
    let mut fx = Fixture::new(Vec::new());
    let path = "/jeux/steamapps/common/Hades/crashpad_handler";
    let mut handler = process(1, path);
    handler.steam_app_id = Some(1145360);
    let game = steam_game(&mut fx);
    fx.store
        .find_or_create_program(path, "crashpad_handler", Some(game))
        .unwrap();
    assert_eq!(fx.key(&handler, LONG), None);
}

/// Rangé dans un jeu par l'utilisateur, le même outil reste suivi : sa
/// correction l'emporte sur les listes.
#[test]
fn a_crash_handler_the_user_filed_under_a_game_stays_tracked() {
    let mut fx = Fixture::new(Vec::new());
    let path = "/jeux/steamapps/common/Hades/crashpad_handler";
    let program = fx
        .store
        .find_or_create_program(path, "crashpad_handler", None)
        .unwrap();
    fx.store.mark_game(program.id, None, 0).unwrap();
    assert!(fx.key(&process(1, path), NO_FULLSCREEN).is_some());
}

/// Java d'un jeu installé n'est exclu que faute de catalogue qui le
/// possède : un catalogue illisible ne lui retire pas son jeu.
#[test]
fn a_java_game_stays_tracked_without_its_catalog() {
    let mut fx = Fixture::new(Vec::new());
    let path = "/jeux/steamapps/common/Hades/jre/bin/java";
    let game = steam_game(&mut fx);
    fx.store
        .find_or_create_program(path, "java", Some(game))
        .unwrap();
    assert!(fx.key(&process(1, path), NO_FULLSCREEN).is_some());
}

#[test]
fn an_unknown_program_writes_nothing_until_fullscreen_lasts() {
    let mut fx = Fixture::new(Vec::new());
    let tool = process(1, "/opt/outil/outil");
    assert_eq!(fx.key(&tool, NO_FULLSCREEN), None);
    assert_eq!(
        fx.key(&tool, FULLSCREEN_HINT - Duration::from_secs(1)),
        None
    );
    assert_eq!((fx.count("program"), fx.count("game")), (0, 0));

    let key = fx.key(&tool, FULLSCREEN_HINT).unwrap();
    let tracked = fx.recognizer.tracked(&key).unwrap();
    assert_eq!(tracked.detection, Detection::Heuristic);
    assert_eq!(tracked.game, None);
    assert_eq!(fx.count("program"), 1);
    // Non reconnu : proposé dès qu'une session l'aura vu tourner.
    assert_eq!(program_state(&fx), ("unrecognized".to_owned(), None));
}

#[test]
fn siblings_of_the_executable_are_read_once_for_hints() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("UnityPlayer.dll"), b"").unwrap();
    let exe = dir.path().join("jeu.exe");
    let mut fx = Fixture::new(Vec::new());
    let key = fx.key(&process(1, exe.to_str().unwrap()), NO_FULLSCREEN);
    let tracked = fx.recognizer.tracked(key.as_deref().unwrap()).unwrap();
    assert_eq!(
        (tracked.game, tracked.detection),
        (None, Detection::Heuristic)
    );
    assert_eq!(fx.count("game"), 0);
}

#[test]
fn a_catalog_refresh_does_not_read_the_siblings_again() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("outil");
    let tool = process(1, exe.to_str().unwrap());
    let mut fx = Fixture::new(Vec::new());
    assert_eq!(fx.key(&tool, NO_FULLSCREEN), None);
    // Un fichier apparu ensuite à côté n'est pas vu : les voisins ne se
    // lisent qu'au premier passage, même après la relecture des catalogues.
    std::fs::write(dir.path().join("UnityPlayer.dll"), b"").unwrap();
    fx.recognizer.refresh_if_due(Monotonic(CATALOG_REFRESH));
    assert_eq!(fx.key_at(&tool, NO_FULLSCREEN, CATALOG_REFRESH), None);
    assert_eq!(fx.count("program"), 0);
    // Le plein écran prolongé le fait toujours suivre.
    assert!(fx.key_at(&tool, FULLSCREEN_HINT, CATALOG_REFRESH).is_some());
}

#[test]
fn a_pending_program_unseen_for_a_whole_refresh_leaves_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("outil");
    let tool = process(1, exe.to_str().unwrap());
    let mut fx = Fixture::new(Vec::new());
    assert_eq!(fx.key(&tool, NO_FULLSCREEN), None);
    // Arrêté : deux relectures passent sans le voir.
    fx.recognizer.refresh_if_due(Monotonic(CATALOG_REFRESH));
    fx.recognizer.refresh_if_due(Monotonic(CATALOG_REFRESH * 2));
    assert!(fx.recognizer.cache.is_empty() && fx.recognizer.stale.is_empty());
    // Relancé, il est examiné comme neuf, voisins compris.
    std::fs::write(dir.path().join("UnityPlayer.dll"), b"").unwrap();
    assert!(
        fx.key_at(&tool, NO_FULLSCREEN, CATALOG_REFRESH * 2)
            .is_some()
    );
}

#[test]
fn a_user_correction_is_followed_and_tagged() {
    let mut fx = Fixture::new(Vec::new());
    let game = fx
        .store
        .game_for_title(
            &tdj_core::identity::Title {
                name: "Mon jeu".into(),
                source: tdj_core::model::SourceKind::Manual,
                external_id: "m".into(),
            },
            0,
        )
        .unwrap();
    let program = fx
        .store
        .find_or_create_program("/opt/x/x.bin", "x", Some(game))
        .unwrap();
    fx.store
        .connection()
        .execute(
            "UPDATE program SET decided_by_user = 1 WHERE id = ?1",
            [program.id.0],
        )
        .unwrap();
    let key = fx.key(&process(1, "/opt/x/x.bin"), NO_FULLSCREEN).unwrap();
    assert_eq!(
        fx.recognizer.tracked(&key),
        Some(&Tracked {
            program: program.id,
            game: Some(game),
            detection: Detection::User
        })
    );
    assert_eq!(fx.count("program"), 1);
}

#[test]
fn a_catalog_refresh_reexamines_pending_programs_only() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    let mut hades = process(1, "/jeux/steamapps/common/Hades/Hades2");
    hades.steam_app_id = Some(1145360);
    // Inconnu de Steam pour l'instant : en attente, rien d'écrit.
    assert_eq!(fx.key(&hades, NO_FULLSCREEN), None);

    steam.0.lock().unwrap().push(hades_on_steam());
    // Avant l'échéance, le catalogue n'est pas relu.
    fx.recognizer
        .refresh_if_due(Monotonic(Duration::from_secs(14 * 60)));
    assert_eq!(fx.key(&hades, NO_FULLSCREEN), None);

    fx.recognizer
        .refresh_if_due(Monotonic(Duration::from_secs(15 * 60)));
    assert_eq!(
        fx.key(&hades, NO_FULLSCREEN).as_deref(),
        Some("steam:1145360")
    );
}

fn wine_hades() -> ProcessInfo {
    let mut hades = process(1, "/jeux/steamapps/common/Hades/Hades2");
    hades.steam_app_id = Some(1145360);
    hades.runs_under_wine = true;
    hades
}

fn program_state(fx: &Fixture) -> (String, Option<i64>) {
    fx.store
        .connection()
        .query_row("SELECT state, game_id FROM program", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap()
}

/// Un jeu installé depuis moins de 15 minutes manque aux catalogues déjà
/// lus : un processus Steam inconnu d'eux les fait relire, au plus une fois
/// par minute, avant que la ligne ne soit écrite.
#[test]
fn a_fresh_steam_game_reloads_the_catalogs_before_it_is_written() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    steam.0.lock().unwrap().push(hades_on_steam());

    let key = fx.key_at(&wine_hades(), NO_FULLSCREEN, Duration::from_secs(61));
    assert_eq!(key.as_deref(), Some("steam:1145360"));
    let tracked = fx.recognizer.tracked("steam:1145360").unwrap();
    assert!(tracked.game.is_some());
    assert_eq!(tracked.detection, Detection::Launcher(Launcher::Steam));
    assert_eq!(fx.store.unrecognized_pending().unwrap(), 0);
    assert_eq!(program_state(&fx).0, "game");
}

/// Un utilitaire de Wine lancé dans le préfixe du jeu avant lui (installation
/// d'un redistribuable) porte l'identifiant Steam du jeu. Exclu, il garde
/// son chemin : il ne fait pas ignorer le jeu qui suit.
#[test]
fn a_wine_helper_in_the_game_prefix_does_not_hide_the_game() {
    let steam = FakeSteam::default();
    steam.0.lock().unwrap().push(hades_on_steam());
    let mut fx = Fixture::new(vec![Box::new(steam)]);
    let mut helper = process(
        2,
        "/jeux/steamapps/compatdata/1145360/pfx/drive_c/windows/system32/reg.exe",
    );
    helper.steam_app_id = Some(1145360);
    helper.runs_under_wine = true;

    assert_eq!(fx.key(&helper, LONG), None);
    assert_eq!(
        fx.key(&wine_hades(), NO_FULLSCREEN).as_deref(),
        Some("steam:1145360")
    );
    assert_eq!(program_state(&fx).0, "game");
}

#[test]
fn catalogs_are_not_reloaded_more_than_once_a_minute() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    steam.0.lock().unwrap().push(hades_on_steam());
    // 30 s après la lecture de départ : trop tôt, le jeu reste inconnu.
    fx.key_at(&wine_hades(), NO_FULLSCREEN, Duration::from_secs(30));
    assert_eq!(program_state(&fx), ("unrecognized".into(), None));
}

/// Vu trop tôt pour relire les catalogues, un jeu Steam en attente les fait
/// relire au sondage suivant passé la minute, sans attendre les 15 minutes.
#[test]
fn a_pending_steam_game_reloads_the_catalogs_once_the_minute_is_past() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    steam.0.lock().unwrap().push(hades_on_steam());
    let mut hades = process(1, "/jeux/steamapps/common/Hades/Hades2");
    hades.steam_app_id = Some(1145360);

    assert_eq!(
        fx.key_at(&hades, NO_FULLSCREEN, Duration::from_secs(30)),
        None
    );
    assert_eq!(
        fx.key_at(&hades, NO_FULLSCREEN, Duration::from_secs(61))
            .as_deref(),
        Some("steam:1145360")
    );
}

/// Écrit comme non reconnu faute de mieux, un programme que les catalogues
/// reconnaissent ensuite devient un jeu, sans l'avis de l'utilisateur.
#[test]
fn an_unrecognized_program_becomes_a_game_once_a_catalog_knows_it() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    let hades = wine_hades();
    // Vu dès la première lecture : il n'en demande pas d'autre avant l'heure.
    let key = fx.key_at(&hades, NO_FULLSCREEN, Duration::ZERO).unwrap();
    assert_eq!(fx.recognizer.tracked(&key).unwrap().game, None);
    assert_eq!(program_state(&fx), ("unrecognized".into(), None));

    steam.0.lock().unwrap().push(hades_on_steam());
    // Entre deux relectures, la décision tient.
    fx.recognizer
        .refresh_if_due(Monotonic(Duration::from_secs(14 * 60)));
    fx.key_at(&hades, NO_FULLSCREEN, Duration::from_secs(14 * 60));
    assert_eq!(fx.recognizer.tracked(&key).unwrap().game, None);

    let at = Duration::from_secs(15 * 60);
    fx.recognizer.refresh_if_due(Monotonic(at));
    // Jusqu'à son réexamen, la décision d'avant sert.
    assert!(fx.recognizer.tracked(&key).is_some());
    fx.key_at(&hades, NO_FULLSCREEN, at);
    let tracked = fx.recognizer.tracked(&key).unwrap();
    assert!(tracked.game.is_some());
    assert_eq!(tracked.detection, Detection::Launcher(Launcher::Steam));
    let (state, game) = program_state(&fx);
    assert_eq!((state.as_str(), game), ("game", tracked.game.map(|g| g.0)));
    assert_eq!(fx.store.unrecognized_pending().unwrap(), 0);
}

/// Windows ne donne pas l'identifiant Steam du processus : un jeu Unity lancé
/// juste après son installation est d'abord non reconnu, puis devient un jeu
/// au sondage suivant, sans attendre les 15 minutes.
#[test]
fn a_fresh_game_without_a_steam_id_is_recognized_on_the_next_poll() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("UnityPlayer.dll"), b"").unwrap();
    let exe = dir.path().join("jeu.exe");
    let jeu = process(1, exe.to_str().unwrap());
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    steam.0.lock().unwrap().push(InstalledGame {
        install_dirs: vec![dir.path().to_owned()],
        ..hades_on_steam()
    });

    let key = fx.poll(&jeu, NO_FULLSCREEN, 120).unwrap();
    assert_eq!(program_state(&fx).0, "unrecognized");
    fx.poll(&jeu, NO_FULLSCREEN, 125);
    let tracked = fx.recognizer.tracked(&key).unwrap();
    assert!(tracked.game.is_some());
    assert_eq!(tracked.detection, Detection::Launcher(Launcher::Steam));
    assert_eq!(program_state(&fx).0, "game");
}

/// Sans indice de moteur, un jeu d'une bibliothèque Steam ne perd pas non
/// plus ses 15 premières minutes.
#[test]
fn a_fresh_game_in_a_steam_library_is_recognized_without_any_hint() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    steam.0.lock().unwrap().push(hades_on_steam());
    let jeu = process(1, "/jeux/steamapps/common/Hades/Hades2");
    assert_eq!(fx.poll(&jeu, NO_FULLSCREEN, 120), None);
    assert!(fx.poll(&jeu, NO_FULLSCREEN, 130).is_some());
    assert_eq!(program_state(&fx).0, "game");
}

/// En attente faute d'indice, un jeu que le plein écran fait suivre fait
/// alors relire les catalogues.
#[test]
fn a_fresh_game_tracked_for_its_fullscreen_is_recognized_on_the_next_poll() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    steam.0.lock().unwrap().push(InstalledGame {
        install_dirs: vec!["/jeux/ailleurs/Hades".into()],
        ..hades_on_steam()
    });
    let jeu = process(1, "/jeux/ailleurs/Hades/Hades2");
    assert_eq!(fx.poll(&jeu, NO_FULLSCREEN, 100), None);
    assert!(fx.poll(&jeu, FULLSCREEN_HINT, 220).is_some());
    fx.poll(&jeu, FULLSCREEN_HINT, 225);
    assert_eq!(program_state(&fx).0, "game");
}

/// Un programme qu'aucun catalogue ne connaît ne les fait relire qu'une fois,
/// même s'il tourne longtemps.
#[test]
fn programs_no_catalog_knows_reload_them_only_once() {
    let steam = FakeSteam::default();
    let mut fx = Fixture::new(vec![Box::new(steam.clone())]);
    let mut unknown = process(1, "/opt/x/x.bin");
    unknown.runs_under_wine = true;
    let tool = process(2, "/jeux/steamapps/common/Outil/outil");
    for secs in [120, 125, 190, 260, 600] {
        fx.poll(&unknown, NO_FULLSCREEN, secs);
        fx.poll(&tool, NO_FULLSCREEN, secs);
    }
    // La lecture de départ, et une seule autre.
    assert_eq!(steam.1.load(Ordering::Relaxed), 2);
}

#[test]
fn a_user_decision_is_not_promoted_by_a_catalog() {
    let steam = FakeSteam::default();
    steam.0.lock().unwrap().push(hades_on_steam());
    let mut fx = Fixture::new(vec![Box::new(steam)]);
    // L'utilisateur a laissé ce programme non reconnu : sa décision tient.
    fx.store
        .find_or_create_program("steam:1145360", "Hades2", None)
        .unwrap();
    fx.store
        .connection()
        .execute("UPDATE program SET decided_by_user = 1", [])
        .unwrap();
    let key = fx
        .key_at(&wine_hades(), NO_FULLSCREEN, Duration::from_secs(61))
        .unwrap();
    let tracked = fx.recognizer.tracked(&key).unwrap();
    assert_eq!((tracked.game, tracked.detection), (None, Detection::User));

    // Une relecture ne le remet pas à l'examen.
    fx.recognizer
        .refresh_if_due(Monotonic(Duration::from_secs(16 * 60)));
    fx.key_at(&wine_hades(), NO_FULLSCREEN, Duration::from_secs(16 * 60));
    assert_eq!(fx.recognizer.tracked(&key).unwrap().game, None);
    assert_eq!(program_state(&fx), ("unrecognized".into(), None));
}

#[test]
fn display_names_keep_their_case() {
    let name = |path: &str| display_name(Path::new(path), "id");
    assert_eq!(name("C:/Jeux/Hades/Hades.exe"), "Hades");
    assert_eq!(name("/opt/Factorio/bin/factorio"), "factorio");
    assert_eq!(
        name("/Applications/Hades.app/Contents/MacOS/Hades"),
        "Hades"
    );
}

mod bench;
