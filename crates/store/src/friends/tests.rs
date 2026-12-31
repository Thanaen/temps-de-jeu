use tdj_core::friends::Friend;
use tdj_core::identity::Title;
use tdj_core::model::{Launcher, SourceKind};
use tdj_core::undo::purge_deadline;

use super::*;
use crate::test_history::{HOUR, History, SATURDAY, history};
use crate::{HistoryDetail, NewSession};

const MIN: i64 = 60_000;

fn friend(id: &str, name: &str, tie: Tie) -> Friend {
    Friend {
        external_id: id.into(),
        name: name.into(),
        tie,
    }
}

fn reading(placed: bool, friends: &[Friend]) -> Reading {
    Reading {
        app: 1,
        placed,
        friends: friends.to_vec(),
    }
}

fn named(tie: Tie, names: &[&str]) -> Option<SessionFriends> {
    let names = names.iter().map(|n| (*n).to_owned()).collect();
    Some(SessionFriends { tie, names })
}

fn together(names: &[&str]) -> Option<SessionFriends> {
    named(Tie::Together, names)
}

/// La dernière session d'Astérie, celle du vendredi 4 décembre.
fn friday(h: &History) -> SessionId {
    let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
    detail.sessions[0].id
}

fn count(h: &History, table: &str) -> i64 {
    h.store
        .connection()
        .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn placed_ms(h: &History, session: SessionId) -> Option<i64> {
    h.store
        .connection()
        .query_row(
            "SELECT placed_ms FROM session WHERE id = ?1",
            [session.0],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn readings_add_up_on_the_session_and_on_the_game() {
    let mut h = history();
    let session = friday(&h);
    let noe = friend("7", "Noé", Tie::Possible);
    for readings in 0..3 {
        let ada = friend("9", "Ada", Tie::Together);
        let friends = if readings == 0 {
            vec![ada, noe.clone()]
        } else {
            vec![ada]
        };
        h.store
            .add_friends(session, &reading(true, &friends), MIN)
            .unwrap();
    }
    let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
    // Noé, vu une minute sans qu'on puisse trancher, n'y est pas nommé.
    assert_eq!(detail.sessions[0].friends, together(&["Ada"]));
    assert_eq!(detail.sessions[1].friends, None);
    let minutes = |n: u64| Duration::from_secs(n * 60);
    assert_eq!(
        detail.friends,
        [
            GameFriend {
                name: "Ada".into(),
                sessions: 1,
                together: minutes(3),
                possible: Duration::ZERO,
            },
            GameFriend {
                name: "Noé".into(),
                sessions: 0,
                together: Duration::ZERO,
                possible: minutes(1),
            },
        ]
    );
    let day = jiff::civil::date(2026, 12, 4);
    let period = tdj_core::stats::Period::week(crate::test_history::this_week());
    let history = h
        .read
        .history_period(period, day.at(23, 0, 0, 0), HistoryDetail::Day(day))
        .unwrap();
    let named: Vec<_> = history
        .sessions
        .iter()
        .map(|s| (s.name.as_str(), s.friends.clone()))
        .collect();
    assert_eq!(
        named,
        [("Orbite basse", None), ("Astérie", together(&["Ada"]))]
    );
}

#[test]
fn a_game_that_never_says_where_the_player_is_stays_unknown() {
    let mut h = history();
    let session = friday(&h);
    assert_eq!(placed_ms(&h, session), None, "jamais demandé");
    h.store
        .add_friends(session, &reading(false, &[]), MIN)
        .unwrap();
    assert_eq!(placed_ms(&h, session), Some(0), "demandé, jamais dit");
    h.store
        .add_friends(session, &reading(true, &[]), MIN)
        .unwrap();
    assert_eq!(placed_ms(&h, session), Some(MIN));
}

#[test]
fn a_friend_keeps_their_last_known_name() {
    let mut h = history();
    let session = friday(&h);
    let mut seen_as = |name: &str| {
        let friends = [friend("9", name, Tie::Together)];
        h.store
            .add_friends(session, &reading(true, &friends), MIN)
            .unwrap();
        let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
        detail.sessions[0].friends.clone()
    };
    assert_eq!(seen_as("[unknown]"), together(&["9"]));
    assert_eq!(seen_as("Ada"), together(&["Ada"]));
    assert_eq!(seen_as(""), together(&["Ada"]));
    assert_eq!(seen_as("Ada L."), together(&["Ada L."]));
    assert_eq!(count(&h, "friend"), 1);
}

#[test]
fn an_erased_session_takes_its_friends_away_after_the_undo_delay() {
    let mut h = history();
    let session = friday(&h);
    let friends = [friend("9", "Ada", Tie::Together)];
    h.store
        .add_friends(session, &reading(true, &friends), MIN)
        .unwrap();

    let erasure = h.store.delete_session(session, SATURDAY).unwrap();
    let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
    assert!(detail.friends.is_empty(), "déjà hors de la fiche");
    assert!(h.store.undo_erasure(&erasure).unwrap());
    let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
    assert_eq!(detail.friends.len(), 1, "l'annulation rend l'ami");

    h.store.delete_session(session, SATURDAY).unwrap();
    h.store.purge_expired(purge_deadline(SATURDAY)).unwrap();
    assert_eq!((count(&h, "session_friend"), count(&h, "friend")), (0, 0));
    // Un relevé demandé avant l'effacement arrive après.
    h.store
        .add_friends(session, &reading(true, &friends), MIN)
        .unwrap();
    assert_eq!(count(&h, "friend"), 0);
}

#[test]
fn a_relaunch_brings_its_friends_to_the_session_it_joins() {
    let mut h = history();
    let program = h
        .store
        .find_or_create_program("exe", "exe", Some(h.orbite))
        .unwrap()
        .id;
    let ada = [friend("9", "Ada", Tie::Together)];
    let both = [ada[0].clone(), friend("7", "Noé", Tie::Together)];
    let start = SATURDAY + HOUR;
    let mut last = None;
    for (at, length, friends) in [(0, 10 * MIN, &ada[..]), (11 * MIN, 30 * MIN, &both[..])] {
        let id = h
            .store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms: start + at,
                local_date: "2026-12-05",
                utc_offset_min: 0,
                detection: tdj_core::model::Detection::Catalog,
                precision: tdj_core::model::Precision::Full,
            })
            .unwrap();
        h.store
            .add_friends(id, &reading(true, friends), MIN)
            .unwrap();
        h.store
            .close_session(
                id,
                &crate::SessionProgress {
                    ended_at_ms: start + at + length,
                    active_ms: length,
                    launched_ms: length,
                    precision: tdj_core::model::Precision::Full,
                },
            )
            .unwrap();
        last = Some(id);
    }
    let last = last.unwrap();
    h.store.coalesce_sessions_after(last).unwrap();

    let detail = h.read.game_detail(h.orbite).unwrap().unwrap();
    assert_eq!(detail.sessions[0].id, last);
    assert_eq!(detail.sessions[0].friends, together(&["Ada", "Noé"]));
    assert_eq!(detail.friends[0].together, Duration::from_secs(120));
    assert_eq!(detail.friends[0].sessions, 1);
    assert_eq!(placed_ms(&h, last), Some(2 * MIN));
}

#[test]
fn the_export_names_the_friends_of_each_session() {
    let mut h = history();
    let now = "2026-12-07T10:00:00[UTC]".parse().unwrap();
    let csv = |h: &History| h.read.export().unwrap().files(crate::Format::Csv, &now);
    assert_eq!(csv(&h).len(), 2, "sans ami, pas de fichier de plus");

    let session = friday(&h);
    let friends = [friend("9", "=Ada", Tie::Together)];
    h.store
        .add_friends(session, &reading(true, &friends), MIN)
        .unwrap();
    let files = csv(&h);
    assert_eq!(files[2].0, "temps-de-jeu-amis.csv");
    assert_eq!(
        files[2].1,
        "\u{feff}game,start,friend,launcher,external_id,together_seconds,possible_seconds\r\n\
         Astérie,2026-12-04T20:00:00+00:00,'=Ada,steam,9,60,0\r\n"
    );
    let json = &h.read.export().unwrap().files(crate::Format::Json, &now)[0].1;
    let json: serde_json::Value = serde_json::from_str(json).unwrap();
    let friends: Vec<_> = json["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["friends"].as_array().unwrap())
        .collect();
    assert_eq!(
        friends,
        [
            &serde_json::json!({"launcher": "steam", "external_id": "9", "name": "=Ada",
                             "together_seconds": 60, "possible_seconds": 0})
        ]
    );
}

#[cfg(feature = "perso")]
#[test]
fn perso_the_copy_sent_away_keeps_times_but_no_identity() {
    let mut h = history();
    let session = friday(&h);
    let friends = [friend("76561190000000009", "Adalovelace", Tie::Together)];
    h.store
        .add_friends(session, &reading(true, &friends), MIN)
        .unwrap();
    let copy = h._dir.path().join("copie.db");
    crate::perso::copy_with_anonymous_friends(&h._dir.path().join("t.db"), &copy).unwrap();

    let bytes = std::fs::read(&copy).unwrap();
    for trace in ["Adalovelace", "76561190000000009"] {
        assert!(!bytes.windows(trace.len()).any(|w| w == trace.as_bytes()));
    }
    assert_eq!(count(&h, "friend"), 1, "la base garde les siens");
    let copied = ReadStore::open(&copy).unwrap();
    let seen = copied.game_detail(h.asterie).unwrap().unwrap().friends;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].name, "ami 1");
    assert_eq!(
        seen[0].together,
        millis(MIN),
        "le temps sert à juger l'essai"
    );
}

/// Sur une session comme sur le jeu, l'ami le plus présent passe d'abord,
/// puis l'ordre des noms à temps égal ; sur le jeu, à temps ensemble égal,
/// le temps « possible » départage, et un ami seulement « possible » vient
/// après ceux vus ensemble.
#[test]
fn friends_come_most_present_first_then_by_name() {
    let mut h = history();
    let session = friday(&h);
    let seen = |id: &str, name: &str| friend(id, name, Tie::Together);
    let add = |h: &mut History, friends: &[Friend]| {
        h.store
            .add_friends(session, &reading(true, friends), MIN)
            .unwrap();
    };
    add(
        &mut h,
        &[seen("3", "Zoé"), seen("2", "Bob"), seen("1", "Ada")],
    );
    add(
        &mut h,
        &[seen("3", "Zoé"), friend("4", "Chloé", Tie::Possible)],
    );
    add(
        &mut h,
        &[
            friend("4", "Chloé", Tie::Possible),
            friend("2", "Bob", Tie::Possible),
        ],
    );
    let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
    assert_eq!(detail.sessions[0].friends, together(&["Zoé", "Ada", "Bob"]));
    let order: Vec<&str> = detail.friends.iter().map(|f| f.name.as_str()).collect();
    // Bob, une minute ensemble comme Ada, a aussi une minute « possible ».
    assert_eq!(order, ["Zoé", "Bob", "Ada", "Chloé"]);
    let day = jiff::civil::date(2026, 12, 4);
    let period = tdj_core::stats::Period::week(crate::test_history::this_week());
    let history = h
        .read
        .history_period(period, day.at(23, 0, 0, 0), HistoryDetail::Day(day))
        .unwrap();
    assert_eq!(
        history.sessions[1].friends,
        together(&["Zoé", "Ada", "Bob"])
    );
}

/// We Were Here, 31/12/2026 : Steam ne place personne une fois la partie
/// lancée, alors que l'ami est sur le jeu du début à la fin. La session le
/// nomme sans dire « ensemble » ; un ami de passage n'y est pas.
#[test]
fn a_session_names_the_friends_on_the_game_when_it_places_nobody() {
    let mut h = history();
    let session = friday(&h);
    let active_ms: i64 = h
        .store
        .connection()
        .query_row(
            "SELECT active_ms FROM session WHERE id = ?1",
            [session.0],
            |r| r.get(0),
        )
        .unwrap();
    let mut named_after = |friends: &[Friend], elapsed_ms: i64| {
        h.store
            .add_friends(session, &reading(false, friends), elapsed_ms)
            .unwrap();
        let detail = h.read.game_detail(h.asterie).unwrap().unwrap();
        detail.sessions[0].friends.clone()
    };
    let ada = friend("9", "Ada", Tie::Possible);
    let noe = friend("7", "Noé", Tie::Possible);
    let short = active_ms / 2 - MIN;
    let both = [ada.clone(), noe];
    assert_eq!(named_after(&both, short), None);
    assert_eq!(named_after(&[ada], MIN), named(Tie::Possible, &["Ada"]));
    // Un autre vu dans la partie : lui seul est nommé.
    let zoe = friend("3", "Zoé", Tie::Together);
    let zoe = [zoe];
    assert_eq!(named_after(&zoe, MIN), together(&["Zoé"]));
    // Même devenue plus présente qu'Ada.
    assert_eq!(named_after(&zoe, active_ms), together(&["Zoé"]));
}

/// Un jeu fusionné dans un autre répond aussi pour lui, dans les deux sens.
#[test]
fn merged_games_share_their_steam_ids() {
    let mut h = history();
    let title = |name: &str, id: &str| Title {
        name: name.into(),
        source: SourceKind::Launcher(Launcher::Steam),
        external_id: id.into(),
    };
    let one = h
        .store
        .game_for_title(&title("Prologue", "111"), 0)
        .unwrap();
    let two = h
        .store
        .game_for_title(&title("Épilogue", "222"), 0)
        .unwrap();
    assert_eq!(h.store.steam_apps(one).unwrap(), [111]);
    h.store
        .connection()
        .execute(
            "UPDATE game SET merged_into = ?1 WHERE id = ?2",
            [two.0, one.0],
        )
        .unwrap();
    for game in [one, two] {
        let mut apps = h.store.steam_apps(game).unwrap();
        apps.sort_unstable();
        assert_eq!(apps, [111, 222]);
    }
}

/// Un relevé sans temps joué dit que Steam a répondu, et ne garde personne.
#[test]
fn a_reading_without_played_time_keeps_no_friend() {
    let mut h = history();
    let session = friday(&h);
    let friends = [friend("9", "Ada", Tie::Together)];
    h.store
        .add_friends(session, &reading(true, &friends), 0)
        .unwrap();
    assert_eq!((placed_ms(&h, session), count(&h, "friend")), (Some(0), 0));
}

/// Garde-fou (docs/perf/amis.md) : les amis se lisent sur les sessions que
/// la fiche vient de lire. Leur coût ne grandit pas avec les amis des
/// autres jeux, et sans ami il reste sous celui d'une relecture de ces
/// sessions.
#[test]
fn a_game_page_finds_friends_without_reading_other_sessions() {
    use crate::counted::{COUNTED_FROM, OF_GAME};
    use crate::test_history::{long_history, vm_steps};
    // Un ami sur chaque session du jeu 2, une par jour ; le jeu 1 en a dix.
    let with_friends = |days| {
        let (dir, read) = long_history(days);
        let conn = rusqlite::Connection::open(dir.path().join("t.db")).unwrap();
        conn.execute_batch(
            "INSERT INTO friend (id, launcher, external_id, name) VALUES (1, 'steam', '1', 'Ada');
             INSERT INTO session_friend (session_id, friend_id, together_ms, possible_ms)
             SELECT id, 1, 60000, 0 FROM session WHERE origin_game_id = 2;",
        )
        .unwrap();
        (dir, read)
    };
    let page = |days| {
        let (_dir, mut read) = with_friends(days);
        vm_steps(&mut read, |read| {
            let detail = read.game_detail(GameId(1)).unwrap().unwrap();
            assert_eq!(detail.sessions.len(), 10);
        })
    };
    let (short, long) = (page(200), page(2000));
    assert!(
        long < short * 2,
        "{short} pas sur 200 jours, {long} sur 2 000"
    );

    // Sans ami, comme dans un build public : rien à lire, rien de relu.
    let (_dir, mut read) = long_history(2000);
    let game = GameId(2);
    let sessions: Vec<SessionId> = read
        .game_detail(game)
        .unwrap()
        .unwrap()
        .sessions
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(sessions.len(), 2000);
    let once = vm_steps(&mut read, |read| {
        let ids: Vec<i64> = read
            .conn
            .prepare(&format!("SELECT s.id {COUNTED_FROM} {OF_GAME}"))
            .unwrap()
            .query_map([game.0], |row| row.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(ids.len(), 2000);
    });
    let friends = vm_steps(&mut read, |read| {
        let seen = read.friends_seen(sessions.iter().copied()).unwrap();
        assert!(seen.totals().is_empty());
    });
    assert!(friends < once, "amis {friends} pas, une relecture {once}");
}
