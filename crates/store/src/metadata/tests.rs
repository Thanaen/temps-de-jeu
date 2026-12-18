use tdj_core::identity::Title;
use tdj_core::model::SourceKind;

use super::*;

const DAY: i64 = RETRY_AFTER_MS;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).unwrap();
    (dir, store)
}

fn game(store: &mut Store, name: &str, source: SourceKind, id: &str) -> GameId {
    store
        .game_for_title(
            &Title {
                name: name.into(),
                source,
                external_id: id.into(),
            },
            0,
        )
        .unwrap()
}

fn steam() -> SourceKind {
    SourceKind::Launcher(Launcher::Steam)
}

fn gog() -> SourceKind {
    SourceKind::Launcher(Launcher::Gog)
}

fn next(store: &Store, now_ms: i64) -> Option<(GameId, Launcher, String)> {
    asked(store, now_ms, &[Launcher::Steam, Launcher::Gog])
}

fn asked(store: &Store, now_ms: i64, launchers: &[Launcher]) -> Option<(GameId, Launcher, String)> {
    store
        .next_metadata_request(now_ms, launchers)
        .unwrap()
        .map(|r| (r.game, r.launcher, r.external_id))
}

fn fetched(name: &str, cover: Option<&str>) -> MetadataOutcome {
    MetadataOutcome {
        official_name: Some(name.into()),
        cover: cover.map(|file| SavedCover {
            file: file.into(),
            tint: None,
        }),
    }
}

/// La source de `game` ne connaît pas le jeu.
fn unknown(store: &Store, game: GameId, launcher: Launcher, id: &str) -> bool {
    store
        .set_unknown(&MetadataRequest {
            game,
            launcher,
            external_id: id.into(),
        })
        .unwrap()
}

#[test]
fn only_steam_and_gog_games_are_asked_oldest_first() {
    let (_dir, mut store) = store();
    let _epic = game(
        &mut store,
        "Brume",
        SourceKind::Launcher(Launcher::Epic),
        "brume",
    );
    let _catalog = game(&mut store, "Lumen", SourceKind::Catalog, "lumen");
    let witcher = game(&mut store, "The Witcher", gog(), "1207658924");
    let hades = game(&mut store, "Hades", steam(), "1145360");
    assert_eq!(
        next(&store, 0),
        Some((witcher, Launcher::Gog, "1207658924".into()))
    );
    assert!(unknown(&store, witcher, Launcher::Gog, "1207658924"));
    assert_eq!(
        next(&store, 0),
        Some((hades, Launcher::Steam, "1145360".into()))
    );
    store
        .set_metadata(hades, &fetched("Hades", Some("1.jpg")), 0)
        .unwrap();
    assert_eq!(next(&store, 10 * DAY), None);
}

#[test]
fn a_failure_is_retried_after_a_day_and_never_a_success() {
    let (_dir, mut store) = store();
    let hades = game(&mut store, "Hades", steam(), "1145360");
    store.note_metadata_attempt(hades, 1_000).unwrap();
    assert_eq!(next(&store, 1_000 + DAY - 1), None);
    assert_eq!(next(&store, 1_000 + DAY).map(|n| n.0), Some(hades));
    store
        .set_metadata(hades, &fetched("Hades", None), 1_000 + DAY)
        .unwrap();
    assert_eq!(next(&store, 100 * DAY), None);
    let (name, cover, status): (Option<String>, Option<String>, String) = store
        .connection()
        .query_row(
            "SELECT official_name, cover_file, status FROM game_metadata WHERE game_id = ?1",
            [hades.0],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (name.as_deref(), cover, status.as_str()),
        (Some("Hades"), None, "fetched")
    );
}

#[test]
fn merged_and_deleted_games_are_not_asked() {
    let (_dir, mut store) = store();
    let a = game(&mut store, "Hades", steam(), "1");
    let b = game(&mut store, "Hades II", steam(), "2");
    store
        .connection()
        .execute("UPDATE game SET merged_into = ?1 WHERE id = ?2", [b.0, a.0])
        .unwrap();
    store
        .connection()
        .execute("UPDATE game SET purge_after = 5 WHERE id = ?1", [b.0])
        .unwrap();
    assert_eq!(next(&store, 0), None);
}

#[test]
fn a_game_with_two_shops_is_asked_to_steam() {
    let (_dir, mut store) = store();
    let hades = game(&mut store, "Hades", gog(), "2");
    store
        .connection()
        .execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, 'steam', '1145360')",
            [hades.0],
        )
        .unwrap();
    assert_eq!(
        next(&store, 0),
        Some((hades, Launcher::Steam, "1145360".into()))
    );
}

#[test]
fn a_game_gone_before_the_answer_is_not_recreated() {
    let (_dir, mut store) = store();
    let hades = game(&mut store, "Hades", steam(), "1");
    store
        .connection()
        .execute("DELETE FROM game WHERE id = ?1", [hades.0])
        .unwrap();
    assert!(
        !store
            .set_metadata(hades, &fetched("Hades", Some("1.jpg")), 0)
            .unwrap()
    );
    assert!(store.cover_files().unwrap().is_empty());
}

#[test]
fn the_official_name_is_shown_and_covers_are_listed() {
    let (_dir, mut store) = store();
    let hades = game(&mut store, "hades.exe", steam(), "1");
    store
        .set_metadata(hades, &fetched("Hades", Some("1.jpg")), 0)
        .unwrap();
    assert_eq!(store.game_name(hades).unwrap().unwrap().name, "Hades");
    assert_eq!(store.cover_files().unwrap(), ["1.jpg"]);
}

#[test]
fn a_failure_dated_in_the_future_is_retried_after_the_clock_went_back() {
    let (_dir, mut store) = store();
    let hades = game(&mut store, "Hades", steam(), "1");
    store.note_metadata_attempt(hades, 400 * DAY).unwrap();
    assert_eq!(next(&store, 10 * DAY).map(|n| n.0), Some(hades));
}

#[test]
fn a_merged_game_shows_the_cover_of_the_game_that_absorbed_it() {
    let (dir, mut store) = store();
    let hades = game(&mut store, "Hades", steam(), "1145360");
    let copy = game(&mut store, "hades.exe", SourceKind::Catalog, "hades");
    let celeste = game(&mut store, "Celeste", steam(), "504230");
    store
        .set_metadata(hades, &fetched("Hades", Some("1-1000.jpg")), 1_000)
        .unwrap();
    store
        .set_metadata(celeste, &fetched("Celeste", None), 1_000)
        .unwrap();
    store
        .conn
        .execute(
            "UPDATE game SET merged_into = ?2 WHERE id = ?1",
            [copy.0, hades.0],
        )
        .unwrap();
    let read = ReadStore::open(&dir.path().join("t.db")).unwrap();
    let mut covers = read.covers().unwrap();
    covers.sort();
    assert_eq!(
        covers,
        [
            (hades, "1-1000.jpg".to_owned()),
            (copy, "1-1000.jpg".to_owned())
        ]
    );
    // Neutre : pas de teinte ; colorée : sous le jeu et sa copie fusionnée.
    assert!(read.cover_tints().unwrap().is_empty());
    let red = CoverTint {
        hue: 29.0,
        chroma: 0.25,
    };
    store.set_cover_tint("1-1000.jpg", Some(red)).unwrap();
    let mut tints = read.cover_tints().unwrap();
    tints.sort_by_key(|(game, _)| *game);
    assert_eq!(tints, [(hades, red), (copy, red)]);
}

#[test]
fn only_the_given_launchers_are_asked_in_their_order() {
    let (_dir, mut store) = store();
    let _hades = game(&mut store, "Hades", steam(), "1145360");
    let heroic = SourceKind::Launcher(Launcher::Heroic);
    let brume = game(&mut store, "Brume", heroic, "Brume");
    let local = [Launcher::Lutris, Launcher::Heroic];
    assert_eq!(
        asked(&store, 0, &local),
        Some((brume, Launcher::Heroic, "Brume".to_owned()))
    );
    // Le même jeu connu de Lutris : Lutris, premier de la liste.
    store
        .connection()
        .execute(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, 'lutris', 'brume')",
            [brume.0],
        )
        .unwrap();
    assert_eq!(
        asked(&store, 0, &local),
        Some((brume, Launcher::Lutris, "brume".to_owned()))
    );
    assert_eq!(asked(&store, 0, &[]), None);
}

const SOURCES: [Launcher; 4] = [
    Launcher::Steam,
    Launcher::Gog,
    Launcher::Lutris,
    Launcher::Heroic,
];

/// Une boutique qui ne connaît pas le jeu passe la main à la source
/// suivante, aussitôt, et n'est plus jamais redemandée.
#[test]
fn a_source_that_does_not_know_the_game_hands_over_to_the_next() {
    let (_dir, mut store) = store();
    let brume = game(&mut store, "Brume", gog(), "1207");
    // Le même jeu, installé par Heroic : rattaché par son nom.
    let heroic = SourceKind::Launcher(Launcher::Heroic);
    assert_eq!(game(&mut store, "Brume", heroic, "1207"), brume);
    assert_eq!(
        asked(&store, 0, &SOURCES),
        Some((brume, Launcher::Gog, "1207".into()))
    );
    store.note_metadata_attempt(brume, 0).unwrap();
    assert!(unknown(&store, brume, Launcher::Gog, "1207"));
    assert_eq!(
        asked(&store, 0, &SOURCES),
        Some((brume, Launcher::Heroic, "1207".into()))
    );
    // Heroic n'a pas encore la jaquette : retentée le lendemain, à Heroic
    // seulement.
    store.note_metadata_attempt(brume, 0).unwrap();
    assert_eq!(asked(&store, DAY - 1, &SOURCES), None);
    assert_eq!(
        asked(&store, DAY, &SOURCES),
        Some((brume, Launcher::Heroic, "1207".into()))
    );
    // Heroic ne le connaît pas non plus : le jeu n'est plus demandé...
    store.note_metadata_attempt(brume, DAY).unwrap();
    assert!(unknown(&store, brume, Launcher::Heroic, "1207"));
    assert_eq!(asked(&store, 100 * DAY, &SOURCES), None);
    // ... sauf à une source qui s'y rattache ensuite.
    let lutris = SourceKind::Launcher(Launcher::Lutris);
    assert_eq!(game(&mut store, "Brume", lutris, "brume"), brume);
    assert_eq!(
        asked(&store, 100 * DAY, &SOURCES),
        Some((brume, Launcher::Lutris, "brume".into()))
    );
}

/// Une base d'avant : la boutique d'un jeu avait dit « inconnu » pour le
/// jeu entier. Le jeu est redemandé à ses autres sources.
#[test]
fn an_older_unavailable_game_is_asked_to_its_other_sources() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.db");
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        crate::MIGRATIONS.to_version(&mut conn, 2).unwrap();
        conn.execute_batch(
            "INSERT INTO game (id, detected_name, created_at) VALUES (1, 'Brume', 0), (2, 'Solo', 0),
                 (3, 'Lumen', 0), (4, 'Hades', 0);
             INSERT INTO game_source (game_id, launcher, external_id) VALUES
                 (1, 'gog', '1207'), (1, 'heroic', '1207'),
                 (2, 'steam', '10'),
                 (3, 'heroic', 'lumen'), (3, 'steam', '20'), (3, 'gog', '30'),
                 (4, 'steam', '40');
             INSERT INTO game_metadata (game_id, status, last_attempt_at) VALUES
                 (1, 'unavailable', 0), (2, 'unavailable', 0), (3, 'unavailable', 0),
                 (4, 'fetched', 0);",
        )
        .unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(
        asked(&store, 0, &SOURCES),
        Some((GameId(1), Launcher::Heroic, "1207".into()))
    );
    store.note_metadata_attempt(GameId(1), 0).unwrap();
    // Steam, première boutique, avait répondu pour Lumen : GOG passe avant
    // Heroic. Solo n'a pas d'autre source, Hades a sa réponse.
    assert_eq!(
        asked(&store, 0, &SOURCES),
        Some((GameId(3), Launcher::Gog, "30".into()))
    );
    store.note_metadata_attempt(GameId(3), 0).unwrap();
    assert_eq!(asked(&store, 0, &SOURCES), None);
}

fn tints(store: &Store) -> Vec<(Option<String>, Option<f64>, Option<f64>)> {
    store
        .connection()
        .prepare("SELECT cover_file, cover_hue, cover_chroma FROM game_metadata ORDER BY game_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Une jaquette arrive avec sa teinte ; celles d'une version d'avant
/// attendent la leur, que l'agent range ensuite.
#[test]
fn a_cover_comes_with_its_tint_and_older_ones_get_theirs_later() {
    let (_dir, mut store) = store();
    let hades = game(&mut store, "Hades", steam(), "1");
    let trap = game(&mut store, "Trap", steam(), "2");
    let red = CoverTint {
        hue: 29.0,
        chroma: 0.25,
    };
    let outcome = MetadataOutcome {
        official_name: None,
        cover: Some(SavedCover {
            file: "1.jpg".into(),
            tint: Some(red),
        }),
    };
    store.set_metadata(hades, &outcome, 0).unwrap();
    store
        .set_metadata(trap, &fetched("Trap", Some("2.jpg")), 0)
        .unwrap();
    assert!(store.untinted_covers().unwrap().is_empty());
    assert_eq!(
        tints(&store),
        [
            (Some("1.jpg".into()), Some(29.0), Some(0.25)),
            (Some("2.jpg".into()), None, Some(0.0)),
        ]
    );

    store
        .connection()
        .execute_batch("UPDATE game_metadata SET cover_hue = NULL, cover_chroma = NULL")
        .unwrap();
    assert_eq!(store.untinted_covers().unwrap(), ["1.jpg", "2.jpg"]);
    store.set_cover_tint("1.jpg", Some(red)).unwrap();
    store.set_cover_tint("2.jpg", None).unwrap();
    // Une jaquette que la base ne cite plus n'est pas écrite.
    store.set_cover_tint("0.jpg", None).unwrap();
    assert!(store.untinted_covers().unwrap().is_empty());
    assert_eq!(
        tints(&store),
        [
            (Some("1.jpg".into()), Some(29.0), Some(0.25)),
            (Some("2.jpg".into()), None, Some(0.0)),
        ]
    );
}
