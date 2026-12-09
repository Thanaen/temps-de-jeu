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
    }
}

/// Le menu lit les catalogues de l'interface ligne à ligne : chaque message
/// qu'il prend doit y tenir sur une ligne, dans les deux langues.
#[test]
fn every_menu_text_comes_from_both_catalogs() {
    let ids = [
        "app-name",
        "home-today",
        "tray-idle",
        "tray-playing",
        "duration-less-than",
        "named-duration",
        "tray-open",
        "tray-quit",
    ];
    for catalog in [FR, EN] {
        for id in ids {
            let value = message(catalog, id).unwrap_or_else(|| panic!("{id} absent"));
            assert!(!value.trim().is_empty(), "{id} vide");
        }
        for id in ["named-duration", "tray-playing"] {
            let pattern = message(catalog, id).unwrap();
            assert!(pattern.contains("{ $name }") && pattern.contains("{ $duration }"));
        }
    }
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

fn alpha(pixels: &[u8], size: u32, x: u32, y: u32) -> u8 {
    pixels[((y * size + x) * 4 + 3) as usize]
}

#[test]
fn the_dial_is_a_ring_with_a_hand_on_a_clear_ground() {
    let size = 32;
    let pixels = dial_pixels(size, false);
    assert_eq!(pixels.len(), (size * size * 4) as usize);
    // Coins vides, anneau plein en haut, vide entre l'anneau et le centre
    // du côté opposé à l'aiguille, centre marqué.
    assert_eq!(alpha(&pixels, size, 0, 0), 0);
    assert_eq!(alpha(&pixels, size, 31, 31), 0);
    assert_eq!(alpha(&pixels, size, 16, 3), 255);
    assert_eq!(alpha(&pixels, size, 10, 22), 0);
    assert_eq!(alpha(&pixels, size, 16, 16), 255);
}

#[test]
fn a_session_shows_on_the_dial() {
    let size = 32;
    let (idle, playing) = (dial_pixels(size, false), dial_pixels(size, true));
    assert_ne!(idle, playing);
    // La forme change, pas seulement la couleur (gabarit monochrome sous
    // macOS) : un point plein au centre, plus d'aiguille vers deux heures.
    let hub = |pixels: &[u8]| {
        (8..24)
            .filter(|&x| alpha(pixels, size, x, 16) == 255)
            .count()
    };
    assert!(
        hub(&playing) >= 2 * hub(&idle),
        "{} {}",
        hub(&playing),
        hub(&idle)
    );
    let mirrored = |pixels: &[u8]| alpha(pixels, size, 20, 13) == alpha(pixels, size, 11, 18);
    assert!(!mirrored(&idle), "l'aiguille rompt la symétrie");
    assert!(mirrored(&playing), "le point est rond");
    let center = &playing[((16 * size + 16) * 4) as usize..][..3];
    assert_eq!(center, &LIVE[..3]);
}
