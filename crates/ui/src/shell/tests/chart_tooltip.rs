//! L'infobulle des barres de la semaine, sur l'accueil.

use super::*;
use crate::theme::motion;

fn hover(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

fn wait(by: Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

/// Vendredi, seul jour joué de la semaine, partagé entre deux jeux : une
/// barre de 140 px en deux morceaux, dans la moitié droite du graphique.
fn a_day_of_two_games(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let (mut fixture, cx) = open(cx, "2026-12-05T21:36:00Z");
    fixture.play("Chroniques d'Aldéria", "2026-12-04", 9_000_000);
    fixture.play("Orbite", "2026-12-04", 6_000_000);
    fixture.send(cx, FeedEvent::DataChanged);
    (fixture, cx)
}

/// L'infobulle ouverte en arrivant sur un morceau par la valeur au-dessus de
/// la barre est tout de suite celle du morceau : aucune autre ne la remplace.
#[gpui::test]
fn a_bar_part_reached_from_above_opens_a_single_tooltip(cx: &mut TestAppContext) {
    let (_fixture, cx) = a_day_of_two_games(cx);
    let part = cx.debug_bounds("chart-part-1").unwrap();
    hover(
        cx,
        part.center() - point(px(0.), part.size.height / 2. + px(8.)),
    );
    wait(motion::TOOLTIP_DELAY / 2, cx);
    hover(cx, part.center());
    wait(motion::TOOLTIP_DELAY / 2, cx);
    let first = cx.debug_bounds("tooltip").expect("infobulle affichée");
    wait(motion::TOOLTIP_DELAY, cx);
    assert_eq!(cx.debug_bounds("tooltip"), Some(first));
}

/// D'un morceau à l'autre, l'infobulle change de texte sur place, sans
/// disparaître ni laisser voir celle du jour.
#[gpui::test]
fn the_tooltip_follows_the_pointed_bar_part_in_place(cx: &mut TestAppContext) {
    let (_fixture, cx) = a_day_of_two_games(cx);
    let below = cx.debug_bounds("chart-part-0").unwrap();
    let above = cx.debug_bounds("chart-part-1").unwrap();
    hover(cx, above.center());
    wait(motion::TOOLTIP_DELAY, cx);
    let orbite = cx.debug_bounds("tooltip").expect("infobulle affichée");

    // Entre les deux morceaux, elle reste celle d'un morceau.
    hover(cx, point(below.center().x, below.top() + px(1.)));
    let gap = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert_eq!(gap.size.height, orbite.size.height);

    hover(cx, below.center());
    let alderia = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert!(alderia.size.width > orbite.size.width);
    assert_eq!(alderia.top_right(), orbite.top_right());
    wait(motion::TOOLTIP_DELAY * 2, cx);
    assert_eq!(cx.debug_bounds("tooltip"), Some(alderia));

    // Sous la barre, le nom du jour rend le texte du jour entier.
    hover(cx, point(below.center().x, below.bottom() + px(12.)));
    let day = cx.debug_bounds("tooltip").expect("infobulle affichée");
    assert!(day.size.width > alderia.size.width);
    assert_eq!(day.top_right(), alderia.top_right());
}

/// Sorti du morceau par le haut, même lentement, le pointeur retrouve le
/// texte du jour.
#[gpui::test]
fn leaving_a_bar_part_slowly_gives_the_day_back(cx: &mut TestAppContext) {
    let (_fixture, cx) = a_day_of_two_games(cx);
    let part = cx.debug_bounds("chart-part-1").unwrap();
    hover(cx, part.center());
    wait(motion::TOOLTIP_DELAY, cx);
    let game = cx.debug_bounds("tooltip").expect("infobulle affichée");
    for up in [1., 2., 8.] {
        hover(cx, point(part.center().x, part.top() - px(up)));
        let day = cx.debug_bounds("tooltip").expect("infobulle affichée");
        assert!(day.size.width > game.size.width, "à {up} px");
    }
}
