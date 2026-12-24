use tdj_core::format::NBSP;
use tdj_core::model::{GameId, Precision};
use tdj_core::platform::AutostartState;
use tdj_core::protocol::CurrentSession;

use super::*;

const MINUTE: i64 = 60_000;

fn live(today_active_ms: i64, current: Option<(&str, i64)>) -> Live {
    Live {
        now: 0,
        current: current.map(|(name, active_ms)| CurrentSession {
            game_id: GameId(1),
            name: name.into(),
            session_started_at: 0,
            active_ms,
        }),
        today_active_ms,
        unrecognized_pending: 0,
        precision: Precision::Full,
        autostart: AutostartState::Enabled,
        update_available: None,
        update_ready: false,
    }
}

/// Le menu lit les catalogues de l'interface ligne à ligne : chaque message
/// qu'il prend doit y tenir sur une ligne, dans les deux langues.
#[test]
fn every_menu_text_comes_from_both_catalogs() {
    for lang in [Lang::Fr, Lang::En] {
        let texts = Texts::new(lang);
        for pattern in [&texts.playing, &texts.named_duration] {
            assert!(pattern.contains("{ $name }") && pattern.contains("{ $duration }"));
        }
    }
}

/// Une esperluette reste visible : seule, un menu natif la prendrait pour une
/// touche d'accès.
#[test]
fn an_ampersand_in_a_name_survives_the_menu() {
    let lines = Lines::of(
        &live(MINUTE, Some(("Ratchet & Clank", MINUTE))),
        &Texts::new(Lang::En),
    );
    assert_eq!(
        lines.game,
        format!("Now playing: Ratchet && Clank, 1{NBSP}min")
    );
    assert!(
        lines
            .tooltip
            .ends_with(&format!("Ratchet & Clank, 1{NBSP}min"))
    );
}

#[test]
fn the_menu_shows_the_game_and_the_day_in_the_language_of_the_app() {
    let fr = Texts::new(Lang::Fr);
    let playing = Lines::of(&live(125 * MINUTE, Some(("Hades", 72 * MINUTE))), &fr);
    assert_eq!(
        playing.game,
        format!("En cours{NBSP}: Hades, 1{NBSP}h{NBSP}12")
    );
    assert_eq!(
        playing.today,
        format!("Aujourd’hui{NBSP}: 2{NBSP}h{NBSP}05")
    );
    assert!(playing.playing);

    let en = Texts::new(Lang::En);
    let idle = Lines::of(&live(41 * MINUTE, None), &en);
    assert_eq!(idle.game, "Tracking on: no game running");
    assert_eq!(idle.tooltip, "Temps de Jeu");
    assert_eq!(idle.today, format!("Today: 41{NBSP}min"));
    assert!(!idle.playing);
}

#[test]
fn a_session_under_a_minute_is_not_zero() {
    let lines = Lines::of(
        &live(20_000, Some(("Hades", 20_000))),
        &Texts::new(Lang::Fr),
    );
    assert_eq!(
        lines.game,
        format!("En cours{NBSP}: Hades, moins de 1{NBSP}min")
    );
    assert_eq!(
        lines.today,
        format!("Aujourd’hui{NBSP}: moins de 1{NBSP}min")
    );
}

/// Un nom se coupe, jamais une durée.
#[test]
fn a_long_name_is_cut_and_the_duration_kept_whole() {
    let name = "The Elder Scrolls V: Skyrim Special Edition Anniversary";
    let lines = Lines::of(
        &live(90 * MINUTE, Some((name, 90 * MINUTE))),
        &Texts::new(Lang::En),
    );
    let shown = lines.game.strip_prefix("Now playing: ").unwrap();
    let (shown, duration) = shown.split_once(", 1").unwrap();
    assert!(shown.ends_with('…'), "{shown}");
    assert_eq!(shown.chars().count(), NAME_MAX);
    assert_eq!(duration, format!("{NBSP}h{NBSP}30"));
    // Le nom entier reste lisible dans l'infobulle de l'icône.
    assert_eq!(
        lines.tooltip,
        format!("Temps de Jeu\nNow playing: {name}, 1{NBSP}h{NBSP}30")
    );

    let short = Lines::of(
        &live(MINUTE, Some(("Celeste", MINUTE))),
        &Texts::new(Lang::En),
    );
    assert_eq!(short.game, format!("Now playing: Celeste, 1{NBSP}min"));
}
