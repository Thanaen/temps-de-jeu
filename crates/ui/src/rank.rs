//! La liste des jeux les plus joués, sur l'accueil et dans l'Historique :
//! jaquette, nom, durée et barre de part, du plus joué au moins joué.

use std::collections::HashMap;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Rgba, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};
use tdj_store::{GameId, GameTotal};

use crate::cover::Covers;
use crate::duration::{DurationStyle, duration};
use crate::i18n::{I18n, Template, Text};
use crate::name::{NameStyle, name_label};
use crate::theme::{Colors, radius, space, type_size};

/// Ce que lit un lecteur d'écran pour un jeu et sa durée.
pub fn spoken(game: &GameTotal, i18n: &I18n) -> SharedString {
    let duration = i18n.duration_spoken(game.active);
    SharedString::from(i18n.template(Template::NamedDuration {
        name: &game.name,
        duration: &duration,
    }))
}

/// Une ligne de la liste : jaquette, nom, durée et barre de part.
fn rank_row(
    index: usize,
    game: &GameTotal,
    top: std::time::Duration,
    tint: Option<Rgba>,
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
) -> Stateful<Div> {
    let share = (game.active.as_secs_f64() / top.as_secs_f64().max(1.)) as f32;
    let name = NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::MEDIUM,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    div()
        .id(("rank", index))
        .debug_selector(move || format!("rank-{index}"))
        .role(Role::ListItem)
        .aria_label(spoken(game, i18n))
        .flex()
        .items_center()
        .gap(space::S4)
        .py(px(10.))
        .when(index > 0, |row| {
            row.border_t_1().border_color(colors.border_subtle)
        })
        .child(covers.visual(game.id, &game.name, 40., colors))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::S2)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space::S2)
                        .child(name_label(("rank-name", index), &game.name, name, None))
                        // Place du bouton « … » du menu Corriger : réservée, pour
                        // que rien ne bouge quand il apparaît (DESIGN.md, règle 1).
                        .child(div().flex_none().w(px(32.)).h_0())
                        .child(duration(
                            ("rank-time", index),
                            game.active,
                            &DurationStyle::lead(colors, FontWeight::NORMAL),
                            i18n,
                        )),
                )
                .child(
                    div()
                        .h(px(4.))
                        .w_full()
                        .rounded(radius::SM)
                        .bg(colors.data_track)
                        .child(
                            div()
                                .h(px(4.))
                                .w(relative(share.clamp(0., 1.)))
                                .min_w(px(2.))
                                .rounded(radius::SM)
                                .bg(tint.unwrap_or(colors.data_bar)),
                        ),
                ),
        )
}

/// La liste des jeux les plus joués, du plus joué au moins joué. Sur
/// l'accueil, la barre de part de chaque jeu est à sa couleur (`tints`) :
/// la liste sert de légende aux barres de la semaine (#115).
pub fn rank_list(
    games: &[GameTotal],
    tints: Option<&HashMap<GameId, Rgba>>,
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
) -> Stateful<Div> {
    let top = games
        .first()
        .map_or(std::time::Duration::ZERO, |g| g.active);
    div()
        .id("rank-list")
        .role(Role::List)
        .aria_label(SharedString::from(i18n.text(Text::HomeTop)))
        .flex()
        .flex_col()
        .children(games.iter().enumerate().map(|(i, game)| {
            let tint = tints.and_then(|tints| tints.get(&game.id).copied());
            rank_row(i, game, top, tint, i18n, colors, covers)
        }))
}
