use super::*;

fn read(color: Rgba) -> Oklch {
    Oklch::from_srgb(bytes(color))
}

fn covers(tints: &[(i64, f64, f64)]) -> HashMap<GameId, CoverTint> {
    tints
        .iter()
        .map(|&(id, hue, chroma)| (GameId(id), CoverTint { hue, chroma }))
        .collect()
}

/// Une jaquette bleue vive et une verte terne : même clarté pour le thème,
/// chroma ramenée entre 0,07 et 0,11, teinte gardée.
#[test]
fn cover_tints_share_the_theme_lightness() {
    let covers = covers(&[(1, 250.0, 0.25), (2, 140.0, 0.075)]);
    for (colors, lightness) in [(Colors::dark(), 0.72), (Colors::light(), 0.59)] {
        let tints = game_tints(&[GameId(1), GameId(2)], &covers, &colors);
        let blue = read(tints[&GameId(1)]);
        let green = read(tints[&GameId(2)]);
        assert!((blue.l - lightness).abs() < 0.01, "{blue:?}");
        assert!(
            (blue.c - 0.11).abs() < 0.01 && turn(blue.h, 250.0) < 3.0,
            "{blue:?}"
        );
        assert!((green.l - lightness).abs() < 0.01, "{green:?}");
        assert!(
            (green.c - 0.075).abs() < 0.01 && turn(green.h, 140.0) < 5.0,
            "{green:?}"
        );
    }
}

/// Une jaquette orange ne prend pas la couleur d'aujourd'hui : un brun.
#[test]
fn a_cover_close_to_the_accent_turns_brown() {
    let colors = Colors::dark();
    let accent = read(colors.accent).h;
    let covers = covers(&[(1, accent + 10.0, 0.2)]);
    let rust = read(game_tints(&[GameId(1)], &covers, &colors)[&GameId(1)]);
    assert!(rust.c <= 0.071, "{rust:?}");
    assert!((rust.l - 0.68).abs() < 0.01, "{rust:?}");
}

/// Sans jaquette colorée, la teinte vient de la palette de repli et reste
/// la même d'une semaine à l'autre ; deux jeux de repli diffèrent.
#[test]
fn games_without_a_coloured_cover_get_a_stable_fallback() {
    let colors = Colors::dark();
    let none = HashMap::new();
    let alone = game_tints(&[GameId(7)], &none, &colors)[&GameId(7)];
    let with_other = game_tints(&[GameId(3), GameId(7)], &none, &colors);
    assert_eq!(read(alone).h.round(), FALLBACK_HUES[7 % 6].round());
    assert!(read(with_other[&GameId(3)]).distance(read(with_other[&GameId(7)])) >= DISTINCT);
    for color in with_other.values() {
        assert!(turn(read(*color).h, read(colors.accent).h) > 40.0);
    }
}

/// Deux jaquettes de même couleur : le moins joué change de clarté.
#[test]
fn two_games_of_the_same_colour_stay_apart() {
    let colors = Colors::dark();
    let covers = covers(&[(1, 250.0, 0.12), (2, 252.0, 0.12)]);
    let tints = game_tints(&[GameId(1), GameId(2)], &covers, &colors);
    let first = read(tints[&GameId(1)]);
    let second = read(tints[&GameId(2)]);
    assert!((first.l - 0.72).abs() < 0.01, "{first:?}");
    assert!((second.l - 0.60).abs() < 0.01, "{second:?}");
    assert!(first.distance(second) >= DISTINCT);
}

/// Une jaquette presque grise n'a pas de couleur à elle : son jeu prend la
/// palette de repli, comme un jeu sans jaquette.
#[test]
fn a_faint_cover_takes_the_fallback_palette() {
    let colors = Colors::dark();
    let faint = covers(&[(4, 99.0, 0.068)]);
    let tint = read(game_tints(&[GameId(4)], &faint, &colors)[&GameId(4)]);
    let fallback = read(game_tints(&[GameId(4)], &HashMap::new(), &colors)[&GameId(4)]);
    assert!(tint.distance(fallback) < 0.005, "{tint:?} {fallback:?}");
    assert!(turn(tint.h, 99.0) > 90.0, "{tint:?}");
}

/// Des jaquettes vives de teintes voisines (jaune, kaki, vert) : la couleur
/// montrée à l'écran garde l'écart entre chaque paire de jeux.
#[test]
fn neighbouring_hues_stay_apart_on_screen() {
    for colors in [Colors::dark(), Colors::light()] {
        let ranked: Vec<GameId> = (1..=5).map(GameId).collect();
        let covers = covers(&[
            (1, 88.0, 0.2),
            (2, 99.0, 0.12),
            (3, 141.0, 0.2),
            (4, 110.0, 0.15),
            (5, 75.0, 0.18),
        ]);
        let tints = game_tints(&ranked, &covers, &colors);
        for (i, a) in ranked.iter().enumerate() {
            for b in &ranked[i + 1..] {
                let gap = read(tints[a]).distance(read(tints[b]));
                assert!(gap >= DISTINCT, "{a:?} {b:?} {gap}");
            }
        }
    }
}

/// Un bleu-vert et un rose, bien distincts pour la plupart des gens, se
/// confondent pour un deutéranope : le second change de clarté.
#[test]
fn colours_stay_apart_for_a_deuteranope() {
    let colors = Colors::dark();
    let covers = covers(&[(1, 189.0, 0.08), (2, 350.0, 0.11)]);
    let tints = game_tints(&[GameId(1), GameId(2)], &covers, &colors);
    let [teal, pink] = [tints[&GameId(1)], tints[&GameId(2)]].map(bytes);
    let gap = Oklch::from_srgb(deuteranopia(teal)).distance(Oklch::from_srgb(deuteranopia(pink)));
    assert!(gap >= 0.05, "{gap}");
    assert!(turn(Oklch::from_srgb(pink).h, 350.0) < 5.0);
}

/// Les six jeux de la semaine de démonstration : chaque paire reste
/// distincte, pour tous et pour un deutéranope.
#[test]
fn a_demo_week_stays_apart_for_everyone() {
    let colors = Colors::dark();
    let ranked: Vec<GameId> = (1..=6).map(GameId).collect();
    let covers = covers(&[
        (1, 189.0, 0.079),
        (2, 35.0, 0.131),
        (3, 269.0, 0.118),
        (5, 141.0, 0.12),
        (6, 88.0, 0.153),
    ]);
    let tints = game_tints(&ranked, &covers, &colors);
    let shown: Vec<[u8; 3]> = ranked.iter().map(|g| bytes(tints[g])).collect();
    for (i, a) in shown.iter().enumerate() {
        for b in &shown[i + 1..] {
            let seen = Oklch::from_srgb(*a).distance(Oklch::from_srgb(*b));
            let deutan =
                Oklch::from_srgb(deuteranopia(*a)).distance(Oklch::from_srgb(deuteranopia(*b)));
            assert!(
                seen >= 0.08 && deutan >= 0.05,
                "{a:?} {b:?} {seen} {deutan}"
            );
        }
    }
}

/// Le gris est réservé aux jeux hors de la liste : aucun jeu ne s'en
/// approche, même à jaquette grisâtre bleutée, en clair comme en sombre.
#[test]
fn no_game_looks_like_the_grey_of_the_others() {
    for colors in [Colors::dark(), Colors::light()] {
        let grey = bytes(colors.data_bar);
        for hue in (200..=270).step_by(10) {
            let covers = covers(&[(1, f64::from(hue), 0.07)]);
            let tint = bytes(game_tints(&[GameId(1)], &covers, &colors)[&GameId(1)]);
            let seen = Oklch::from_srgb(tint).distance(Oklch::from_srgb(grey));
            assert!(seen >= DISTINCT, "{hue} {seen}");
        }
    }
}
