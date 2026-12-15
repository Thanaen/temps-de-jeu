use tdj_core::format::{Lang, NBSP};

use super::*;

const ONE_MINUTE: Duration = Duration::from_secs(60);

fn m(n: u32) -> Duration {
    ONE_MINUTE * n
}

fn part(fill: u32, m: u32) -> BarPart {
    BarPart {
        fill: gpui::rgb(fill),
        name: format!("{fill:x}"),
        active: ONE_MINUTE * m,
    }
}

/// Les morceaux font la barre au pixel près, 3 px au moins chacun, avec
/// 2 px entre eux.
#[test]
fn parts_fill_their_bar_to_the_pixel() {
    let heights = heights(&[m(166), m(85), m(29)], 140.);
    assert_eq!(heights.iter().sum::<f32>() + 2. * PART_GAP, 140.);
    assert!(heights.iter().all(|h| *h >= PART_MIN && h.fract() == 0.));
    assert_eq!(heights, [78., 42., 16.]);
}

/// Une barre courte ne grandit pas au-delà de sa valeur : elle garde ses
/// premiers jeux et réunit les suivants en un morceau gris, sans infobulle.
#[test]
fn a_short_bar_folds_what_does_not_fit() {
    let fr = I18n::new(Lang::Fr);
    let grey = gpui::rgb(0x111111);
    let parts = [part(0xaa0000, 10), part(0x00aa00, 4), part(0x0000aa, 1)];
    let fills = |height| -> Vec<Rgba> {
        pieces(&parts, height, &fr, grey)
            .iter()
            .map(|piece| piece.fill)
            .collect()
    };
    // 3 morceaux de 3 px et leurs écarts : 13 px.
    assert_eq!(fills(13.).len(), 3);
    assert_eq!(fills(12.), [parts[0].fill, grey]);
    assert_eq!(fills(3.), [grey]);
    let short = pieces(&parts, 9., &fr, grey);
    assert_eq!(short[1].active, m(5));
    assert_eq!(short[1].tip, None);
    let room: f32 = heights(&[m(10), m(5)], 9.).iter().sum::<f32>() + PART_GAP;
    assert_eq!(room, 9.);
}

/// Un morceau par jeu de la liste, du plus joué de la semaine en bas, à sa
/// couleur ; les autres réunis en gris, nommés par le jeu s'il est seul.
#[test]
fn a_day_splits_into_listed_games_then_the_others() {
    let fr = I18n::new(Lang::Fr);
    let colors = Colors::dark();
    let week: Vec<GameTotal> = [
        "Astérie",
        "Rouille & Braise",
        "Orbite basse",
        "Le Dernier Phare",
    ]
    .iter()
    .zip(1..)
    .map(|(name, id)| GameTotal {
        id: GameId(id),
        name: (*name).into(),
        active: m(400 - 100 * id as u32),
    })
    .collect();
    let tints: HashMap<GameId, Rgba> = (1..=4)
        .map(|id| (GameId(id), gpui::rgb(id as u32)))
        .collect();
    let day = [(GameId(3), m(40)), (GameId(1), m(30)), (GameId(4), m(20))];
    let split = |shown| -> Vec<(String, Rgba, u64)> {
        split_by_game(&day, &week, shown, &tints, &fr, &colors)
            .into_iter()
            .map(|p| (p.name.replace(NBSP, "~"), p.fill, p.active.as_secs() / 60))
            .collect()
    };
    let tint = |id: u32| gpui::rgb(id);
    assert_eq!(
        split(3),
        [
            ("Astérie".into(), tint(1), 30),
            ("Orbite basse".into(), tint(3), 40),
            ("Le Dernier Phare".into(), colors.data_bar, 20)
        ]
    );
    assert_eq!(
        split(2),
        [
            ("Astérie".into(), tint(1), 30),
            ("2~autres jeux".into(), colors.data_bar, 60)
        ]
    );
    assert_eq!(split(0), [("3~jeux".into(), colors.data_bar, 90)]);
    assert_eq!(split(4)[2], ("Le Dernier Phare".into(), tint(4), 20));
    assert!(split_by_game(&[], &week, 2, &tints, &fr, &colors).is_empty());
}
