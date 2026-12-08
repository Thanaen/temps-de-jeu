//! Une durée à l'écran (design-system.md, section 2) : chiffres en Azeret
//! Mono, unité en Instrument Sans 500 dans la couleur secondaire. À partir de
//! 32 px, l'unité passe à 42 % du corps, sans descendre sous 13 px. Une durée
//! ne se coupe jamais, ne rétrécit jamais et ne s'arrondit pas (DESIGN.md,
//! règle 12).

use std::time::Duration;

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Pixels, Rgba, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};
use tdj_core::format::{DurationParts, Lang, NBSP, number};

use crate::i18n::{I18n, Text};
use crate::theme::{font, type_size};

/// Corps à partir duquel l'unité se réduit.
const BIG: f32 = 32.;

pub struct DurationStyle {
    pub size: Pixels,
    pub weight: FontWeight,
    pub color: Rgba,
    pub unit_color: Rgba,
    /// Rapproche le premier chiffre de la marge : le « 1 » de la fonte
    /// numérique a plus de blanc à sa gauche que les autres chiffres.
    pub optical: bool,
}

/// Ligne de base d'un texte au-dessus du bas de sa boîte, en fraction du
/// corps, pour un interligne de 1 (design-system.md, section 7).
fn baseline(ascent: f32, descent: f32) -> f32 {
    (1. - ascent - descent) / 2. + descent
}

/// La durée `ms`, nommée `id` pour les technologies d'assistance, qui la lisent
/// en toutes lettres.
pub fn duration(
    id: impl Into<ElementId>,
    ms: i64,
    style: &DurationStyle,
    i18n: &I18n,
) -> Stateful<Div> {
    let duration = Duration::from_millis(u64::try_from(ms).unwrap_or(0));
    let size: f32 = style.size.into();
    let big = size >= BIG;
    let unit_size = if big {
        (size * 0.42).round().max(type_size::SMALL.into())
    } else {
        size
    };
    let gap = if big {
        (size * 0.12).round()
    } else {
        (size * 0.2).round().max(2.)
    };
    // Unité posée sur la ligne de base des chiffres : GPUI aligne les bas de boîtes.
    let lift = size * baseline(font::NUMERIC_ASCENT, font::NUMERIC_DESCENT)
        - unit_size * baseline(font::TEXT_ASCENT, font::TEXT_DESCENT);

    let num = |text: String| {
        div()
            .flex_none()
            .font_family(font::NUMERIC)
            .text_size(style.size)
            .font_weight(style.weight)
            .line_height(relative(1.))
            .text_color(style.color)
            .child(SharedString::from(text))
    };
    let unit = |text: String| {
        div()
            .flex_none()
            .mb(px(lift))
            .font_family(font::TEXT)
            .text_size(px(unit_size))
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(1.))
            .text_color(style.unit_color)
            .child(SharedString::from(text))
    };
    // Le français sépare les milliers d'un écart de mise en page, plus étroit
    // que l'espace de la fonte numérique.
    let hours = |hours: u64| {
        let group_gap = px((size * 0.16).round().max(2.));
        let text = number(hours, i18n.lang());
        let groups: Vec<_> = if i18n.lang() == Lang::Fr {
            text.split(NBSP).map(str::to_owned).collect()
        } else {
            vec![text]
        };
        div()
            .flex()
            .items_end()
            .gap(group_gap)
            .children(groups.into_iter().map(num))
    };

    let mut parts = div().flex().items_end().flex_none().gap(px(gap));
    let mut first_digit = '0';
    match DurationParts::of(duration) {
        DurationParts::Zero => {
            parts = parts.child(num("0".into())).child(unit("min".into()));
        }
        DurationParts::UnderMinute => {
            first_digit = '1';
            parts = parts
                .child(unit(i18n.text(Text::DurationLessThan)))
                .child(num("1".into()))
                .child(unit("min".into()));
        }
        DurationParts::Minutes(minutes) => {
            first_digit = minutes.to_string().chars().next().unwrap_or('0');
            parts = parts
                .child(num(minutes.to_string()))
                .child(unit("min".into()));
        }
        DurationParts::HoursMinutes { hours: h, minutes } => {
            first_digit = h.to_string().chars().next().unwrap_or('0');
            parts = parts
                .child(hours(h))
                .child(unit("h".into()))
                .child(num(format!("{minutes:02}")));
        }
    }
    let shift =
        if style.optical && !matches!(DurationParts::of(duration), DurationParts::UnderMinute) {
            size * if first_digit == '1' { 0.07 } else { 0.045 }
        } else {
            0.
        };
    parts
        .id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(i18n.duration_spoken(duration)))
        .ml(px(-shift.round()))
}
