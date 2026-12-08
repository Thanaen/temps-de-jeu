//! Les morceaux de l'accueil : étiquettes, liste des jeux les plus joués, bloc
//! « Tout est prêt ».

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    div, px, relative,
};
use tdj_store::GameTotal;

use crate::banners::{Destination, Go};
use crate::duration::{DurationStyle, duration};
use crate::focus::focus_ring;
use crate::i18n::{Counted, I18n, Template, Text};
use crate::icon::Icon;
use crate::monogram::monogram;
use crate::name::{NameStyle, name_label};
use crate::theme::{Colors, radius, space, type_size};

/// Étiquette d'une valeur (« Aujourd'hui »), lue avec elle.
pub fn label(id: &'static str, text: String, colors: &Colors) -> Stateful<Div> {
    let text = SharedString::from(text);
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .text_size(type_size::BODY)
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(colors.text_secondary)
        .child(text)
}

/// Texte courant de 13 px, une phrase d'aide ou une comparaison.
pub fn small(text: impl Into<SharedString>, color: gpui::Rgba) -> Div {
    div()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(color)
        .child(text.into())
}

fn game_duration(
    id: impl Into<gpui::ElementId>,
    ms: i64,
    i18n: &I18n,
    colors: &Colors,
) -> Stateful<Div> {
    duration(
        id,
        ms,
        &DurationStyle {
            size: type_size::LEAD,
            weight: FontWeight::MEDIUM,
            color: colors.text_primary,
            unit_color: colors.text_secondary,
            optical: false,
        },
        i18n,
    )
}

/// Jeux du jour sous le temps du jour : jusqu'à deux, puis « et N autres jeux ».
/// Trois lignes sont réservées (DESIGN.md, règle 1) par l'appelant.
pub fn today_lines(games: &[GameTotal], i18n: &I18n, colors: &Colors) -> Stateful<Div> {
    let shown = &games[..games.len().min(2)];
    let rest = games.len() - shown.len();
    let lines = shown.iter().enumerate().map(|(i, game)| {
        let spoken = i18n.duration_spoken(std::time::Duration::from_millis(
            game.active_ms.max(0) as u64
        ));
        let text = tdj_core::format::duration(
            std::time::Duration::from_millis(game.active_ms.max(0) as u64),
            i18n.lang(),
        );
        div()
            .id(("today-game", i))
            .role(Role::ListItem)
            .aria_label(SharedString::from(i18n.template(
                Template::NamedDuration,
                &[("name", &game.name), ("duration", &spoken)],
            )))
            .flex()
            .gap(space::S2)
            .min_w_0()
            .child(
                name_label(
                    ("today-name", i),
                    &game.name,
                    &NameStyle {
                        size: type_size::SMALL,
                        weight: FontWeight::NORMAL,
                        color: colors.text_secondary,
                    },
                )
                .flex_initial(),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_size(type_size::SMALL)
                    .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                    .text_color(colors.text_primary)
                    .child(SharedString::from(text)),
            )
    });
    div()
        .id("today-games")
        .role(Role::List)
        .aria_label(SharedString::from(i18n.text(Text::HomeToday)))
        .flex()
        .flex_col()
        .gap(px(2.))
        .children(lines)
        .when(rest > 0, |list| {
            list.child(small(
                i18n.count(Counted::OthersToday, rest as u64),
                colors.text_secondary,
            ))
        })
}

/// Une ligne de la liste : jaquette, nom, durée et barre de part.
fn rank_row(
    index: usize,
    game: &GameTotal,
    top_ms: i64,
    i18n: &I18n,
    colors: &Colors,
) -> Stateful<Div> {
    let spoken = i18n.duration_spoken(std::time::Duration::from_millis(
        game.active_ms.max(0) as u64
    ));
    let share = (game.active_ms as f64 / top_ms.max(1) as f64) as f32;
    div()
        .id(("rank", index))
        .role(Role::ListItem)
        .aria_label(SharedString::from(i18n.template(
            Template::NamedDuration,
            &[("name", &game.name), ("duration", &spoken)],
        )))
        .flex()
        .items_center()
        .gap(space::S4)
        .py(px(10.))
        .when(index > 0, |row| {
            row.border_t_1().border_color(colors.border_subtle)
        })
        .child(monogram(&game.name, 40., colors))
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
                        .child(name_label(
                            ("rank-name", index),
                            &game.name,
                            &NameStyle {
                                size: type_size::LEAD,
                                weight: FontWeight::MEDIUM,
                                color: colors.text_primary,
                            },
                        ))
                        // Place du bouton « … » du menu Corriger : réservée, pour
                        // que rien ne bouge quand il apparaît (DESIGN.md, règle 1).
                        .child(div().flex_none().w(px(32.)).h_0())
                        .child(game_duration(
                            ("rank-time", index),
                            game.active_ms,
                            i18n,
                            colors,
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
                                .bg(colors.data_bar),
                        ),
                ),
        )
}

/// La liste des jeux les plus joués, du plus joué au moins joué.
pub fn rank_list(games: &[GameTotal], i18n: &I18n, colors: &Colors) -> Stateful<Div> {
    let top_ms = games.first().map_or(1, |g| g.active_ms);
    div()
        .id("rank-list")
        .role(Role::List)
        .aria_label(SharedString::from(i18n.text(Text::HomeTop)))
        .flex()
        .flex_col()
        .children(
            games
                .iter()
                .enumerate()
                .map(|(i, game)| rank_row(i, game, top_ms, i18n, colors)),
        )
}

/// « et 4 autres jeux cette semaine » : déplie la liste sur place.
pub fn expander(
    text: String,
    open: bool,
    focus: &FocusHandle,
    colors: &Colors,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let (rest, hover) = (colors.text_secondary, colors.text_primary);
    let ring = focus_ring(colors, colors.bg_app);
    let text = SharedString::from(text);
    div()
        .id("rank-expander")
        .group("rank-expander")
        .track_focus(focus)
        .role(Role::Button)
        .aria_label(text.clone())
        .aria_expanded(open)
        .self_start()
        .flex()
        .items_center()
        .gap(space::S1)
        .h(crate::theme::size::CONTROL_HEIGHT)
        .rounded(radius::MD)
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(rest)
        .hover(move |style| style.text_color(hover))
        .focus_visible(move |style| style.shadow(ring))
        .on_click(on_click)
        .child(text)
        .child(
            if open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            }
            .element(px(14.), rest)
            .group_hover("rank-expander", move |style| style.text_color(hover)),
        )
}

/// Bloc « Tout est prêt », tant qu'aucune session n'est mesurée. Le fond
/// déborde de 12 px : le texte reste aligné sur la colonne. Si un programme non
/// reconnu attend, la deuxième ligne devient un lien vers l'écran des
/// programmes.
pub fn ready_card(
    waiting: u32,
    focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    go: &Go,
) -> AnyElement {
    let step = |icon: Icon, text: String| {
        div()
            .flex()
            .items_start()
            .gap(space::S3)
            .child(
                div()
                    .flex_none()
                    .pt(px(2.))
                    .text_color(colors.text_secondary)
                    .child(icon.element(px(16.), colors.text_secondary)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(type_size::BODY)
                    .line_height(relative(1.45))
                    .text_color(colors.text_secondary)
                    .child(SharedString::from(text)),
            )
    };
    let second: AnyElement = if waiting > 0 {
        let text = SharedString::from(i18n.count(Counted::UnrecognizedWaiting, u64::from(waiting)));
        let (rest, hover) = (colors.text_primary, colors.text_primary);
        let ring = focus_ring(colors, colors.bg_surface);
        let go = std::rc::Rc::clone(go);
        let _ = hover;
        div()
            .id("ready-waiting")
            .track_focus(focus)
            .role(Role::Link)
            .aria_label(text.clone())
            .flex()
            .items_start()
            .gap(space::S3)
            .rounded(radius::MD)
            .cursor_pointer()
            .focus_visible(move |style| style.shadow(ring))
            .on_click(move |_, window, cx| go(Destination::Unrecognized, window, cx))
            .child(
                div()
                    .flex_none()
                    .pt(px(2.))
                    .text_color(rest)
                    .child(Icon::Help.element(px(16.), rest)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(type_size::BODY)
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.45))
                    .text_color(colors.text_primary)
                    .child(text),
            )
            .child(
                div()
                    .flex_none()
                    .pt(px(3.))
                    .text_color(colors.text_secondary)
                    .child(Icon::ChevronRight.element(px(14.), colors.text_secondary)),
            )
            .into_any_element()
    } else {
        step(Icon::Clock, i18n.text(Text::ReadyClock)).into_any_element()
    };
    let title = SharedString::from(i18n.text(Text::ReadyTitle));
    div()
        .id("ready-card")
        .role(Role::Group)
        .aria_label(SharedString::from(i18n.text(Text::ReadyAria)))
        .mt(space::S4)
        .mx(-space::S3)
        .flex()
        .flex_col()
        .gap(space::S3)
        .pt(space::S4)
        .px(space::S3)
        .pb(space::S3)
        .bg(colors.bg_surface)
        .border_1()
        .border_color(colors.border_subtle)
        .rounded(radius::LG)
        .text_color(colors.text_primary)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(type_size::LEAD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                        .child(title),
                )
                .child(small(i18n.text(Text::ReadyNoSetup), colors.text_secondary)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::S2)
                .pt(space::S1)
                .child(step(Icon::Play, i18n.text(Text::ReadyPlay)))
                .child(second),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::S2)
                .pt(space::S3)
                .border_t_1()
                .border_color(colors.border_subtle)
                .text_size(type_size::CAPTION)
                .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                .text_color(colors.text_tertiary)
                .child(Icon::Lock.element(px(14.), colors.text_tertiary))
                .child(SharedString::from(i18n.text(Text::ReadyPrivacy))),
        )
        .into_any_element()
}
