//! Les morceaux de l'Historique : le total de la période et les lignes des
//! sessions du jour choisi.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative,
};

use tdj_core::stats::Gap;

use super::model::Row;
use crate::cover::Covers;
use crate::duration::{DurationStyle, duration};
use crate::focus::inset_focus_ring;
use crate::friends::{hours_with_friends, spoken_with_friends};
use crate::i18n::{I18n, Template, Text};
use crate::name::{NameStyle, name_label};
use crate::text::{gap_line, label};
use crate::theme::{Colors, radius, size, space, type_size};

/// Le fond du survol d'une ligne déborde de 12 px de chaque côté ; le contenu
/// ne bouge pas.
pub(super) const ROW_BLEED: gpui::Pixels = px(12.);

/// « Temps de jeu », le total de la période et son écart avec la période
/// d'avant.
pub fn period_total(
    total: std::time::Duration,
    gap: Option<Gap>,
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
        .child(gap_line("history-compare", gap, i18n, colors))
}

/// Une session : jaquette, nom, heures, durée. Un clic, ou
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
    let aria = spoken_with_friends(aria, session.friends.as_ref(), i18n);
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
    let hours = hours_with_friends(
        ("history-session-with", index),
        hours,
        session.friends.as_ref(),
        i18n,
        colors,
    );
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
                .child(duration(
                    ("history-session-time", index),
                    row.active,
                    &DurationStyle::lead(colors, FontWeight::NORMAL),
                    i18n,
                )),
        )
}

/// Les lignes des sessions du jour, dans l'ordre où elles ont commencé.
/// `on_open` reçoit le rang de la ligne cliquée.
pub fn session_rows(
    rows: &[Row<'_>],
    focus: &[FocusHandle],
    i18n: &I18n,
    colors: &Colors,
    covers: &Covers,
    on_open: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Vec<Stateful<Div>> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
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
        })
        .collect()
}
