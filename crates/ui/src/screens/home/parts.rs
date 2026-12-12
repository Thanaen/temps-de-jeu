//! Les morceaux de l'accueil : jeux du jour, bloc « Tout est prêt ».

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    div, px, relative,
};
use tdj_store::GameTotal;

use crate::i18n::{Counted, I18n, Text};
use crate::icon::Icon;
use crate::link::link;
use crate::name::{NameStyle, name_label};
use crate::rank::spoken;
use crate::text::{exposed, small};
use crate::theme::{Colors, radius, space, type_size};
use crate::tooltip::BoundsCell;

/// Jeux du jour sous le temps du jour : jusqu'à deux, puis « et N autres jeux ».
/// Trois lignes sont réservées (DESIGN.md, règle 1) par l'appelant.
pub fn today_lines(
    games: &[GameTotal],
    below: &BoundsCell,
    i18n: &I18n,
    colors: &Colors,
) -> Stateful<Div> {
    let shown = &games[..games.len().min(2)];
    let rest = games.len() - shown.len();
    let name = NameStyle {
        size: type_size::SMALL,
        weight: FontWeight::NORMAL,
        color: colors.text_secondary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    let lines = shown.iter().enumerate().map(|(i, game)| {
        div()
            .id(("today-game", i))
            .role(Role::ListItem)
            .aria_label(spoken(game, i18n))
            .flex()
            .gap(space::S2)
            .min_w_0()
            .child(
                name_label(("today-name", i), &game.name, name, Some(below.clone())).flex_initial(),
            )
            .child(
                small(i18n.duration(game.active), colors.text_primary)
                    .flex_none()
                    .whitespace_nowrap(),
            )
    });
    div()
        .id("today-games")
        .role(Role::List)
        .aria_label(SharedString::from(i18n.text(Text::HomeTodayGames)))
        .flex()
        .flex_col()
        .gap(px(2.))
        .children(lines)
        .when(rest > 0, |list| {
            let others = i18n.count(Counted::OthersToday, rest as u64);
            list.child(
                exposed("today-others", others)
                    .text_size(type_size::SMALL)
                    .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                    .text_color(colors.text_secondary),
            )
        })
}

/// Bloc « Tout est prêt », tant qu'aucune session n'est mesurée. Le fond
/// déborde de 12 px : le texte reste aligné sur la colonne. Si un programme non
/// reconnu attend, la deuxième ligne devient un lien vers l'écran des
/// programmes (`on_waiting`).
pub fn ready_card(
    waiting: u32,
    focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    on_waiting: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let step = |id: &'static str, icon: Icon, text: String| {
        div()
            .flex()
            .items_start()
            .gap(space::S3)
            .child(
                div()
                    .flex_none()
                    .pt(px(2.))
                    .child(icon.element(px(16.), colors.text_secondary)),
            )
            .child(
                exposed(id, text)
                    .flex_1()
                    .min_w_0()
                    .text_size(type_size::BODY)
                    .line_height(relative(1.45))
                    .text_color(colors.text_secondary),
            )
    };
    let second: AnyElement = if waiting > 0 {
        let text = SharedString::from(i18n.count(Counted::UnrecognizedWaiting, u64::from(waiting)));
        let (rest, hover) = (colors.text_secondary, colors.text_primary);
        link(
            "ready-waiting",
            focus,
            colors.bg_surface,
            colors,
            on_waiting,
        )
        .aria_label(text.clone())
        .items_start()
        .gap(space::S3)
        .child(
            div().flex_none().pt(px(2.)).child(
                Icon::Help
                    .element(px(16.), rest)
                    .group_hover("ready-waiting", move |style| style.text_color(hover)),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(type_size::BODY)
                .font_weight(FontWeight::MEDIUM)
                .line_height(relative(1.45))
                .text_color(colors.text_primary)
                .child(text),
        )
        .child(
            div().flex_none().pt(px(3.)).child(
                Icon::ChevronRight
                    .element(px(14.), rest)
                    .group_hover("ready-waiting", move |style| style.text_color(hover)),
            ),
        )
        .into_any_element()
    } else {
        step("ready-clock", Icon::Clock, i18n.text(Text::ReadyClock)).into_any_element()
    };
    let title = SharedString::from(i18n.text(Text::ReadyTitle));
    div()
        .id("ready-card")
        .role(Role::Group)
        .aria_label(title.clone())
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
                    exposed("ready-title", title)
                        .text_size(type_size::LEAD)
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT)),
                )
                .child(
                    exposed("ready-no-setup", i18n.text(Text::ReadyNoSetup))
                        .text_size(type_size::SMALL)
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                        .text_color(colors.text_secondary),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::S2)
                .pt(space::S1)
                .child(step("ready-play", Icon::Play, i18n.text(Text::ReadyPlay)))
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
                .child(Icon::Lock.element(px(14.), colors.text_tertiary))
                .child(
                    exposed("ready-privacy", i18n.text(Text::ReadyPrivacy))
                        .text_size(type_size::CAPTION)
                        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                        .text_color(colors.text_tertiary),
                ),
        )
        .into_any_element()
}
