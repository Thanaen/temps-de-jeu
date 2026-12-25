use std::time::{Duration, Instant};

use gpui::TestAppContext;
use tdj_core::format::{Lang, search_key};
use tdj_store::AbsorbedGame;

use super::*;
use crate::screens::testing::{Fixture, marked_game};

#[test]
fn time_before_tracking_is_written_in_whole_hours() {
    let i18n = I18n::new(Lang::Fr);
    let minutes = |m: u64| Duration::from_secs(m * 60);
    let text = |m: u64| Before::of(minutes(m)).text(&i18n);
    assert_eq!(text(118 * 60 + 20), "118\u{a0}h");
    assert_eq!(text(90), "2\u{a0}h");
    assert_eq!(text(1_200 * 60), "1\u{a0}200\u{a0}h");
    // Sous une heure, la durée entière : « 0 h » ne dirait rien.
    assert_eq!(text(41), "41\u{a0}min");
}

fn game(name: &str, absorbed: &[&str]) -> LibraryGame {
    LibraryGame {
        id: tdj_core::model::GameId(1),
        name: name.into(),
        active: Duration::ZERO,
        last_session: None,
        before_tracking: Duration::ZERO,
        absorbed: absorbed
            .iter()
            .enumerate()
            .map(|(index, &name)| AbsorbedGame {
                id: tdj_core::model::GameId(index as i64 + 2),
                name: name.into(),
            })
            .collect(),
    }
}

#[test]
fn search_matches_anywhere_in_the_folded_name() {
    let coeur = game("Cœur de Pierre", &[]);
    assert!(matches(&coeur, &search_key("de pi")));
    assert!(!matches(&coeur, &search_key("donjon")));
    // Vide, tout passe.
    assert!(matches(&coeur, ""));
}

#[test]
fn search_finds_a_game_by_the_name_of_a_game_it_absorbed() {
    let merged = game("Prototype Lumen", &["Lumen (démo)"]);
    assert!(matches(&merged, &search_key("demo")));
}

#[test]
fn the_echoed_query_is_cut_at_24_characters_without_a_space_before_the_ellipsis() {
    let exact = "a".repeat(24);
    assert_eq!(echo(&exact), exact);
    assert_eq!(echo(&"é".repeat(25)), format!("{}…", "é".repeat(24)));
    assert_eq!(
        echo("abc abc abc abc abc abc abc"),
        "abc abc abc abc abc abc…"
    );
}

/// Caché, l'onglet ne relit pas la bibliothèque à chaque écriture de
/// l'agent ; à son ouverture, il montre ce qui a changé entre-temps.
#[gpui::test]
fn the_library_is_read_when_the_tab_shows(cx: &mut TestAppContext) {
    let played = [("2026-12-04", 30)];
    let (mut fixture, cx) = Fixture::open(cx, Screen::Tab(Tab::Home), |store| {
        marked_game(store, "Astérie", &played);
    });
    let list = fixture.games(cx);
    let names = |cx: &mut gpui::VisualTestContext| {
        let mut names = list.read_with(cx, |games, _| games.names_for_test());
        names.sort();
        names
    };
    assert!(names(cx).is_empty());
    fixture.open_screen(cx, Screen::Tab(Tab::Games));
    assert_eq!(names(cx), ["Astérie"]);

    fixture.open_screen(cx, Screen::Tab(Tab::History));
    marked_game(&mut fixture.store, "Orbite", &played);
    fixture.data_changed(cx);
    assert_eq!(names(cx), ["Astérie"]);
    fixture.open_screen(cx, Screen::Tab(Tab::Games));
    assert_eq!(names(cx), ["Astérie", "Orbite"]);

    // Affiché, il suit chaque écriture.
    marked_game(&mut fixture.store, "Cœur", &played);
    fixture.data_changed(cx);
    assert_eq!(names(cx), ["Astérie", "Cœur", "Orbite"]);
}

/// Ce que coûte une écriture de l'agent à l'interface, selon l'onglet
/// affiché (docs/perf/interface-ouverte.md) :
/// `cargo test --release -p tdj-ui --lib screens::games::tests::bench -- --ignored --nocapture`.
#[gpui::test]
#[ignore = "banc"]
fn bench_data_changed(cx: &mut TestAppContext) {
    const RUNS: usize = 21;
    const PER_DAY: usize = 6;
    let last = jiff::civil::date(2026, 12, 4);
    for (games, years) in [(50, 5), (300, 5), (1_000, 10)] {
        let sessions = years * 365 * PER_DAY;
        let (fixture, cx) = Fixture::open(cx, Screen::Tab(Tab::Home), |store| {
            // Un `fsync` par session prendrait des minutes.
            store
                .connection()
                .execute_batch("PRAGMA synchronous = OFF")
                .unwrap();
            let days: Vec<String> = (0..sessions)
                .map(|n| (last - jiff::ToSpan::days((n / PER_DAY) as i64)).to_string())
                .collect();
            // Les sessions de chaque jour vont à six jeux qui se suivent.
            for game in 0..games {
                let played: Vec<(&str, i64)> = days
                    .iter()
                    .skip(game)
                    .step_by(games)
                    .map(|day| (day.as_str(), 45))
                    .collect();
                marked_game(store, &format!("Astérie {game}"), &played);
            }
        });
        for tab in [Tab::Home, Tab::Games] {
            fixture.open_screen(cx, Screen::Tab(tab));
            let mut times: Vec<Duration> = (0..RUNS)
                .map(|_| {
                    let start = Instant::now();
                    fixture.data_changed(cx);
                    start.elapsed()
                })
                .collect();
            times.sort();
            println!(
                "{games} jeux, {years} ans, {sessions} sessions, {tab:?} : médiane {:.2?}",
                times[RUNS / 2]
            );
        }
    }
}
