//! Graphique en barres des jours de la semaine (design-system.md, section 4,
//! « Barres »).
//!
//! Hauteur fixe de 140 px et sept emplacements, remplis ou non : rien ne bouge
//! quand la première minute arrive (DESIGN.md, règles 1 et 2). La durée est
//! écrite au-dessus de chaque barre ; l'échelle est donnée par la plus haute
//! barre, avec un plancher d'une heure. Un jour d'avant le suivi ou à venir n'a
//! ni barre ni valeur (règle 14) ; un jour à 0 min a un simple trait.

use gpui::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, relative,
};
use jiff::civil::Date;

use crate::duration::{DurationStyle, duration};
use crate::i18n::{I18n, Template, Text};
use crate::theme::{Colors, font, motion, radius, size, space, type_size};
use crate::tooltip::tooltip;

/// Un jour du graphique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartDay {
    pub date: Date,
    /// `None` : à venir, ou d'avant le début du suivi.
    pub active_ms: Option<i64>,
    pub today: bool,
}

/// Espace sous la barre la plus haute pour la valeur écrite au-dessus.
const VALUE_ROOM: f32 = 24.;

const ONE_MINUTE_MS: i64 = 60_000;

/// Hauteur de la barre de `ms`, sur une échelle de `scale_ms` pour `height` px.
fn bar_height(ms: i64, scale_ms: i64, height: f32) -> f32 {
    if ms <= 0 {
        return 0.;
    }
    ((ms as f64 / scale_ms as f64) as f32 * height)
        .round()
        .max(3.)
}

/// L'échelle : la plus haute barre, au moins une heure.
fn scale_ms(days: &[ChartDay]) -> i64 {
    let floor = size::CHART_SCALE_FLOOR_MINUTES as i64 * ONE_MINUTE_MS;
    days.iter()
        .filter_map(|d| d.active_ms)
        .fold(floor, i64::max)
}

/// La valeur écrite au-dessus d'une barre. Sous une minute, « < 1 min » : la
/// colonne n'a pas la place de « moins de 1 min » (la durée exacte est dans
/// l'infobulle et le texte lu).
fn value(day: &ChartDay, ms: i64, i18n: &I18n, colors: &Colors, index: usize) -> Div {
    let hot = day.today;
    let weight = if hot {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    };
    let color = if hot {
        colors.text_primary
    } else {
        colors.text_secondary
    };
    let line = div().flex().justify_center().min_h(px(16.)).flex_none();
    if ms > 0 && ms < ONE_MINUTE_MS {
        return line
            .font_family(font::NUMERIC)
            .text_size(type_size::CAPTION)
            .font_weight(weight)
            .text_color(color)
            .whitespace_nowrap()
            .child(SharedString::from(i18n.text(Text::ChartUnderMinute)));
    }
    line.child(duration(
        ("chart-value", index),
        ms,
        &DurationStyle {
            size: type_size::CAPTION,
            weight,
            color,
            unit_color: color,
            optical: false,
        },
        i18n,
    ))
}

/// Ce que lit un lecteur d'écran, et l'infobulle d'une barre.
fn day_text(day: &ChartDay, ms: i64, i18n: &I18n, spoken: bool) -> String {
    let date = i18n.date_long(day.date);
    let duration = if spoken {
        i18n.duration_spoken(std::time::Duration::from_millis(ms.max(0) as u64))
    } else {
        tdj_core::format::duration(
            std::time::Duration::from_millis(ms.max(0) as u64),
            i18n.lang(),
        )
    };
    let template = if day.today {
        Template::ChartDayToday
    } else {
        Template::ChartDay
    };
    i18n.template(template, &[("date", &date), ("duration", &duration)])
}

pub fn week_chart(days: &[ChartDay], i18n: &I18n, colors: &Colors) -> Div {
    let scale = scale_ms(days);
    let height: f32 = size::CHART_HEIGHT.into();
    let top = radius::SM;
    let columns = days.iter().enumerate().map(|(index, day)| {
        let column = div()
            .id(("chart-day", index))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_end()
            .items_center()
            .gap(space::S1);
        let Some(ms) = day.active_ms else {
            return column;
        };
        let fill = if day.today {
            colors.accent
        } else {
            colors.data_bar
        };
        let bar = if ms == 0 {
            // Zéro veut dire « mesuré, et rien joué » : un trait, pas une barre.
            div()
                .w_full()
                .max_w(size::CHART_BAR_MAX_WIDTH)
                .h(px(2.))
                .bg(if day.today {
                    colors.accent
                } else {
                    colors.data_bar_muted
                })
        } else {
            div()
                .w_full()
                .max_w(size::CHART_BAR_MAX_WIDTH)
                .h(px(bar_height(ms, scale, height)))
                .rounded_tl(top)
                .rounded_tr(top)
                .bg(fill)
        };
        let tip = SharedString::from(day_text(day, ms, i18n, false));
        column
            .tooltip_show_delay(motion::TOOLTIP_DELAY)
            .tooltip(tooltip(tip))
            .child(value(day, ms, i18n, colors, index))
            .child(bar)
    });
    let labels = days.iter().map(|day| {
        let strong = day.today;
        div().flex_1().min_w_0().flex().justify_center().child(
            div()
                .px(px(4.))
                .py(px(2.))
                .whitespace_nowrap()
                .text_size(type_size::CAPTION)
                .line_height(relative(1.35))
                .font_weight(if strong {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if strong {
                    colors.text_primary
                } else {
                    colors.text_tertiary
                })
                .child(SharedString::from(i18n.weekday_short(day.date))),
        )
    });
    let spoken: Vec<_> = days
        .iter()
        .filter_map(|day| day.active_ms.map(|ms| day_text(day, ms, i18n, true)))
        .collect();
    let description = format!("{}. {}", i18n.text(Text::HomeChart), spoken.join(", "));
    div()
        .flex()
        .flex_col()
        .gap(space::S1)
        .child(
            div()
                .id("week-chart")
                .role(Role::Image)
                .aria_label(SharedString::from(description))
                .flex()
                .items_end()
                .gap(space::S2)
                .h(px(height + VALUE_ROOM))
                .border_b_1()
                .border_color(colors.border_strong)
                .children(columns),
        )
        .child(div().flex().gap(space::S2).children(labels))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use tdj_core::format::Lang;

    use super::*;

    fn day(ms: Option<i64>, today: bool) -> ChartDay {
        ChartDay {
            date: date(2026, 12, 4),
            active_ms: ms,
            today,
        }
    }

    #[test]
    fn the_scale_has_a_floor_of_one_hour() {
        let minutes = |m: i64| Some(m * ONE_MINUTE_MS);
        assert_eq!(
            scale_ms(&[day(minutes(1), false), day(None, false)]),
            60 * ONE_MINUTE_MS
        );
        assert_eq!(
            scale_ms(&[day(minutes(280), false), day(minutes(90), true)]),
            280 * ONE_MINUTE_MS
        );
    }

    #[test]
    fn a_played_minute_is_always_visible_and_zero_has_no_bar() {
        assert_eq!(bar_height(0, 3_600_000, 140.), 0.);
        assert_eq!(bar_height(ONE_MINUTE_MS, 3_600_000, 140.), 3.);
        assert_eq!(bar_height(3_600_000, 3_600_000, 140.), 140.);
        assert_eq!(bar_height(1_800_000, 3_600_000, 140.), 70.);
    }

    #[test]
    fn a_bar_is_described_with_its_day_and_marks_today() {
        let fr = I18n::new(Lang::Fr);
        let said = |d: &ChartDay, ms| day_text(d, ms, &fr, true).replace('\u{a0}', "~");
        assert_eq!(
            said(&day(None, false), 280 * ONE_MINUTE_MS),
            "vendredi 4~décembre~: 4~heures 40~minutes"
        );
        assert_eq!(
            said(&day(None, true), 0),
            "vendredi 4~décembre~: 0~minute (aujourd’hui)"
        );
        let shown =
            day_text(&day(None, false), 280 * ONE_MINUTE_MS, &fr, false).replace('\u{a0}', "~");
        assert_eq!(shown, "vendredi 4~décembre~: 4~h~40");
        let en = I18n::new(Lang::En);
        assert_eq!(
            day_text(&day(None, true), 20_000, &en, true).replace('\u{a0}', "~"),
            "Friday, December 4: less than a minute (today)"
        );
    }
}
