//! Le calendrier à teintes de la vue Mois (design-system.md, section 4,
//! « Calendrier »).
//!
//! Un jour à 0 min est une case creuse ; quatre teintes vont jusqu'à la plus
//! grosse journée du mois, avec une échelle d'au moins 2 h. Un jour à venir
//! ou d'avant le suivi n'a que son numéro, et ne se choisit pas. Le jour
//! affiché a 2 px de `text_primary`, 1 px de fond, puis sa teinte ;
//! aujourd'hui a son numéro en gras et un trait d'accent sous la case.
//!
//! Au clavier, la sélection suit le focus (DESIGN.md, règle 10) : un seul
//! arrêt de tabulation, sur le jour affiché ; les flèches passent au jour
//! voisin, ou à la même case de la semaine d'avant ou d'après.

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, FocusHandle, FontWeight, InteractiveElement as _, KeyDownEvent, ParentElement as _,
    Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Toggled,
    Window, div, px, relative,
};
use jiff::civil::Date;
use tdj_core::platform::Weekday;
use tdj_core::week::Week;

use super::model::{Slot, heat};
use crate::focus::focus_ring;
use crate::i18n::{I18n, Template, Text};
use crate::theme::{Colors, radius, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// Ce que fait le choix d'un jour.
pub type OnDay = Rc<dyn Fn(Date, &mut Window, &mut App)>;

/// Hauteur d'une case.
const CELL: f32 = 44.;

pub struct Calendar<'a> {
    /// Les jours du mois, du 1er au dernier.
    pub slots: &'a [Slot],
    pub peak: Duration,
    pub today: Date,
    pub first_weekday: Weekday,
    /// Un focus par jour du mois, au rang du jour moins un.
    pub focus: &'a [FocusHandle],
    pub label: String,
    pub on_select: OnDay,
}

/// Le texte du numéro qui se lit le mieux sur la teinte : celui des deux,
/// `text_primary` ou `bg_app`, qui contraste le plus (WCAG).
fn ink(background: Rgba, colors: &Colors) -> Rgba {
    let luminance = |c: Rgba| {
        let f = |v: f32| {
            if v <= 0.039_28 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    };
    let contrast = |a: Rgba, b: Rgba| {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    if contrast(colors.text_primary, background) >= contrast(colors.bg_app, background) {
        colors.text_primary
    } else {
        colors.bg_app
    }
}

fn number(day: Date, bold: bool, color: Rgba) -> Div {
    div()
        .text_size(type_size::CAPTION)
        .line_height(relative(1.))
        .font_weight(if bold {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(color)
        .child(SharedString::from(day.day().to_string()))
}

/// Le trait d'accent d'aujourd'hui, sous la case ; `border` est l'épaisseur
/// du contour de la case, que la position compense.
fn today_mark(border: f32, colors: &Colors) -> Div {
    div()
        .absolute()
        .left(px(-border))
        .right(px(-border))
        .bottom(px(-5. - border))
        .h(px(2.))
        .rounded(px(1.))
        .bg(colors.accent)
}

fn cell(slot: &Slot, calendar: &Calendar<'_>, i18n: &I18n, colors: &Colors) -> Stateful<Div> {
    let day = slot.date;
    let index = day.day() as usize - 1;
    let name = i18n.date_long(day);
    let base = div()
        .id(("history-day", index))
        .debug_selector(move || format!("history-day-{}", index + 1))
        .relative()
        .h(px(CELL))
        .rounded(radius::MD)
        .flex()
        .items_start();
    let Some(active) = slot.active else {
        let said = i18n.template(if day > calendar.today {
            Template::HistoryDayFuture { date: &name }
        } else {
            Template::HistoryDayUntracked { date: &name }
        });
        return base
            .role(Role::Label)
            .aria_label(SharedString::from(said))
            .p(space::S2)
            .child(number(day, false, colors.text_tertiary));
    };
    let level = heat(active, calendar.peak);
    let fill = colors.heat(level);
    let fg = ink(fill, colors);
    let bold = slot.selected || slot.current;
    let date = name.as_str();
    let said = |duration: &str| {
        i18n.template(if slot.current {
            Template::ChartDayToday { date, duration }
        } else {
            Template::ChartDay { date, duration }
        })
    };
    let spoken = said(&i18n.duration_spoken(active));
    let shown = SharedString::from(said(&i18n.duration(active)));
    let focus = calendar.focus[index].clone().tab_stop(slot.selected);
    let ring = focus_ring(colors, colors.bg_app);
    let on_select = Rc::clone(&calendar.on_select);
    let target = focus.clone();
    let cell = base
        .track_focus(&focus)
        .role(Role::Button)
        .aria_label(SharedString::from(spoken))
        .aria_toggled(if slot.selected {
            Toggled::True
        } else {
            Toggled::False
        })
        .cursor_pointer()
        .focus_visible(move |style| style.shadow(ring))
        .on_click(move |_, window, cx| {
            window.focus(&target, cx);
            on_select(day, window, cx);
        });
    let cell = if slot.selected {
        cell.items_stretch()
            .p(px(1.))
            .border_2()
            .border_color(colors.text_primary)
            .bg(colors.bg_app)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_start()
                    .p(space::S2 - px(3.))
                    .rounded(radius::MD - px(3.))
                    .bg(fill)
                    .child(number(day, bold, fg)),
            )
            .when(slot.current, |cell| cell.child(today_mark(2., colors)))
    } else {
        let border = if level == 0 { 1. } else { 0. };
        cell.p(space::S2 - px(border))
            .bg(fill)
            .when(level == 0, |cell| {
                cell.border_1().border_color(colors.border_subtle)
            })
            .child(number(day, bold, fg))
            .when(slot.current, |cell| cell.child(today_mark(border, colors)))
    };
    with_tooltip(cell, Anchor::start(), move |_, _| Some(shown.clone()))
}

/// La grille du mois, sous les noms des jours de la semaine.
pub fn calendar(calendar: Calendar<'_>, i18n: &I18n, colors: &Colors) -> Div {
    let Some(first) = calendar.slots.first().map(|s| s.date) else {
        return div();
    };
    let week = Week::containing(first, calendar.first_weekday);
    let head = week.days().into_iter().map(|day| {
        div()
            .pl(space::S2)
            .text_size(type_size::CAPTION)
            .line_height(relative(type_size::LINE_HEIGHT_TEXT))
            .text_color(colors.text_tertiary)
            .child(SharedString::from(i18n.weekday_short(day)))
    });
    let blanks = (first - week.first()).get_days().max(0) as usize;
    let grid = |id: &'static str| {
        div()
            .id(id)
            .grid()
            .grid_cols(7)
            .gap_x(space::S2)
            .gap_y(px(10.))
    };
    // Les jours qui se choisissent, et celui qui l'est : les flèches passent
    // de l'un à l'autre sans sortir du mois.
    let choosable: Vec<Option<Date>> = calendar
        .slots
        .iter()
        .map(|s| s.active.map(|_| s.date))
        .collect();
    let selected = calendar.slots.iter().position(|s| s.selected);
    let focus: Vec<FocusHandle> = calendar.focus.to_vec();
    let on_select = Rc::clone(&calendar.on_select);
    let days = grid("history-calendar")
        .role(Role::Group)
        .aria_label(SharedString::from(calendar.label.clone()))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let step: isize = match event.keystroke.key.as_str() {
                "left" => -1,
                "right" => 1,
                "up" => -7,
                "down" => 7,
                _ => return,
            };
            let Some(next) = selected.and_then(|at| at.checked_add_signed(step)) else {
                return;
            };
            let Some(Some(day)) = choosable.get(next) else {
                return;
            };
            cx.stop_propagation();
            window.focus(&focus[next], cx);
            on_select(*day, window, cx);
        })
        .children((0..blanks).map(|_| div()))
        .children(
            calendar
                .slots
                .iter()
                .map(|slot| cell(slot, &calendar, i18n, colors)),
        );
    div()
        .flex()
        .flex_col()
        .gap(space::S2)
        .child(grid("history-weekdays").children(head))
        .child(days)
}

/// « Moins », les cinq teintes, « Plus » : lue d'un bloc.
pub fn legend(i18n: &I18n, colors: &Colors) -> Stateful<Div> {
    let caption = |text: Text| {
        div()
            .text_size(type_size::CAPTION)
            .line_height(relative(type_size::LINE_HEIGHT_TEXT))
            .text_color(colors.text_tertiary)
            .child(SharedString::from(i18n.text(text)))
    };
    div()
        .id("history-legend")
        .role(Role::Image)
        .aria_label(SharedString::from(i18n.text(Text::HistoryScale)))
        .flex()
        .items_center()
        .justify_end()
        .gap(space::S2)
        .child(caption(Text::HistoryLess))
        .children((0..5).map(|level| {
            div()
                .size(px(16.))
                .flex_none()
                .rounded(radius::SM + px(1.))
                .bg(colors.heat(level))
                .when(level == 0, |swatch| {
                    swatch.border_1().border_color(colors.border_subtle)
                })
        }))
        .child(caption(Text::HistoryMore))
}
