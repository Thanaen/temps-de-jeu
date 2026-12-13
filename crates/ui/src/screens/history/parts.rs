//! Les morceaux de l'Historique : le total de la période et la liste des
//! sessions du jour choisi.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative,
};

use super::model::Row;
use crate::cover::Covers;
use crate::duration::{DurationStyle, duration};
use crate::focus::inset_focus_ring;
use crate::i18n::{I18n, Template, Text};
use crate::name::{NameStyle, name_label};
use crate::text::{exposed, label};
use crate::theme::{Colors, radius, size, space, type_size};

/// Le fond du survol d'une ligne déborde de 12 px de chaque côté ; le contenu
/// ne bouge pas.
const ROW_BLEED: gpui::Pixels = px(12.);

/// Place du bouton « … » d'une session, réservée (DESIGN.md, règle 1).
const MORE_WIDTH: gpui::Pixels = px(32.);

/// Ce que la ligne de comparaison écrit, et ce qu'un lecteur d'écran en lit.
pub struct CompareLine {
    pub text: String,
    pub spoken: String,
}

/// « Temps de jeu », le total de la période et la ligne de comparaison, dont
/// la place est gardée même vide (DESIGN.md, règle 1).
pub fn period_total(
    total: std::time::Duration,
    compare: Option<CompareLine>,
    i18n: &I18n,
    colors: &Colors,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::S3)
        .child(label(
            "history-total",
            i18n.text(Text::HistoryTotal),
            colors,
        ))
        .child(duration(
            "history-total-time",
            total,
            &DurationStyle::display(colors),
            i18n,
        ))
        .child(div().min_h(px(18.)).when_some(compare, |line, compare| {
            line.child(
                exposed("history-compare", compare.text)
                    .debug_selector(|| "history-compare".into())
                    .aria_label(SharedString::from(compare.spoken))
                    .text_size(type_size::SMALL)
                    .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                    .text_color(colors.text_secondary),
            )
        }))
}

/// Une session : jaquette, nom, heures, place du « … », durée. Un clic, ou
/// Entrée quand elle a le focus, ouvre la fiche du jeu.
fn session_row(
    index: usize,
    row: &Row<'_>,
    focus: &FocusHandle,
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let session = row.session;
    let from = i18n.clock_time(session.started);
    let to = i18n.clock_time(session.ended);
    let spoken = i18n.duration_spoken(row.active);
    let (times, aria) = if row.ongoing {
        (
            format!("{from} – {}", i18n.text(Text::GameOngoing)),
            i18n.template(Template::HistorySessionAriaOngoing {
                name: &session.name,
                from: &from,
                duration: &spoken,
            }),
        )
    } else {
        (
            format!("{from} – {to}"),
            i18n.template(Template::HistorySessionAria {
                name: &session.name,
                from: &from,
                to: &to,
                duration: &spoken,
            }),
        )
    };
    let name = NameStyle {
        size: type_size::LEAD,
        weight: FontWeight::MEDIUM,
        color: colors.text_primary,
        line_height: type_size::LINE_HEIGHT_TEXT,
    };
    let hours = div()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .map(|line| {
            if row.ongoing {
                line.text_color(colors.accent_text)
                    .font_weight(FontWeight::SEMIBOLD)
            } else {
                line.text_color(colors.text_secondary)
            }
        })
        .child(SharedString::from(times));
    let ring = inset_focus_ring(colors);
    div()
        .id(("history-session", index))
        .role(Role::ListItem)
        .when(index > 0, |item| {
            item.border_t_1().border_color(colors.border_subtle)
        })
        .child(
            div()
                .id(("history-session-open", index))
                .debug_selector(move || format!("history-session-{index}"))
                .role(Role::Link)
                .aria_label(SharedString::from(aria))
                .track_focus(focus)
                .h(size::ROW_SESSION_HISTORY)
                .mx(-ROW_BLEED)
                .px(ROW_BLEED)
                .flex()
                .items_center()
                .gap(space::S4)
                .rounded(radius::MD)
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_hover))
                .focus_visible(move |style| style.shadow(ring.clone()))
                .on_click(on_open)
                .child(covers.visual(session.game, &session.name, 40., colors))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(space::S1)
                        .child(name_label(
                            ("history-session-name", index),
                            &session.name,
                            name,
                            None,
                        ))
                        .child(hours),
                )
                .child(div().flex_none().w(MORE_WIDTH))
                .child(duration(
                    ("history-session-time", index),
                    row.active,
                    &DurationStyle::lead(colors, FontWeight::NORMAL),
                    i18n,
                )),
        )
}

/// Les sessions du jour, dans l'ordre où elles ont commencé. `on_open`
/// reçoit le rang de la ligne cliquée.
pub fn session_list(
    rows: &[Row<'_>],
    focus: &[FocusHandle],
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
    on_open: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    div()
        .id("history-sessions")
        .role(Role::List)
        .aria_label(SharedString::from(i18n.text(Text::GameSessions)))
        .mt(space::S1)
        .flex()
        .flex_col()
        .children(rows.iter().enumerate().map(|(index, row)| {
            let on_open = on_open.clone();
            session_row(
                index,
                row,
                &focus[index],
                i18n,
                colors,
                covers,
                move |_, window, cx| on_open(index, window, cx),
            )
        }))
}
