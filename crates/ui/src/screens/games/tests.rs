use std::time::Duration;

use tdj_core::format::{Lang, search_key};
use tdj_store::AbsorbedGame;

use super::*;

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
