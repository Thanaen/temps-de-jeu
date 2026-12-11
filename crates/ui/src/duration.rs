//! Une durée à l'écran (design-system.md, section 2) : chiffres en Azeret
//! Mono, unité en Instrument Sans 500 dans la couleur secondaire. À partir de
//! 32 px, l'unité passe à 42 % du corps, sans descendre sous 13 px. Une durée
//! ne se coupe jamais, ne rétrécit jamais et ne s'arrondit pas (DESIGN.md,
//! règle 12), sauf les heures arrondies d'un graphique de 100 h et plus
//! ([`rounded_hours`]) et le temps compté par un launcher ([`approximate`]).
//! Le nombre de sessions ([`numeral`]) emprunte les mêmes chiffres.

use std::time::Duration;

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Pixels, Rgba, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};
use tdj_core::format::{DurationParts, Lang, NBSP, number};

use crate::i18n::{Counted, I18n, Text};
use crate::theme::{Colors, font, type_size};

/// Corps à partir duquel l'unité se réduit.
const BIG: f32 = 32.;

#[derive(Clone, Copy)]
pub struct DurationStyle {
    pub size: Pixels,
    pub weight: FontWeight,
    pub color: Rgba,
    pub unit_color: Rgba,
    /// Rapproche le premier chiffre de la marge : le « 1 » de la fonte
    /// numérique a plus de blanc à sa gauche que les autres chiffres.
    pub optical: bool,
    /// Faute de place, « moins de 1 min » s'écrit « < 1 min » (graphique de la
    /// semaine) ; la valeur exacte est dans l'infobulle.
    pub compact: bool,
}

impl DurationStyle {
    /// Le temps du jour.
    pub fn hero(colors: &Colors) -> DurationStyle {
        DurationStyle {
            size: type_size::HERO,
            weight: FontWeight::NORMAL,
            color: colors.text_primary,
            unit_color: colors.text_secondary,
            optical: true,
            compact: false,
        }
    }

    /// Le temps de la semaine.
    pub fn display(colors: &Colors) -> DurationStyle {
        DurationStyle {
            size: type_size::DISPLAY,
            ..DurationStyle::hero(colors)
        }
    }

    /// Une ligne de liste ou le bandeau.
    pub fn lead(colors: &Colors, weight: FontWeight) -> DurationStyle {
        DurationStyle {
            size: type_size::LEAD,
            weight,
            optical: false,
            ..DurationStyle::hero(colors)
        }
    }

    /// La valeur d'une barre : une seule couleur pour les chiffres et l'unité.
    pub fn caption(color: Rgba, weight: FontWeight) -> DurationStyle {
        DurationStyle {
            size: type_size::CAPTION,
            weight,
            color,
            unit_color: color,
            optical: false,
            compact: true,
        }
    }
}

/// Ligne de base d'un texte au-dessus du bas de sa boîte, en fraction du
/// corps, pour un interligne de 1 (design-system.md, section 7).
fn baseline(ascent: f32, descent: f32) -> f32 {
    (1. - ascent - descent) / 2. + descent
}

/// Les deux sortes de morceaux d'une durée, à la taille de `style`.
struct Pieces {
    style: DurationStyle,
    size: f32,
    unit_size: f32,
    gap: f32,
    lift: f32,
}

impl Pieces {
    fn new(style: DurationStyle) -> Pieces {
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
        Pieces {
            style,
            size,
            unit_size,
            gap,
            lift,
        }
    }

    fn num(&self, text: impl Into<SharedString>) -> Div {
        div()
            .flex_none()
            .font_family(font::NUMERIC)
            .text_size(self.style.size)
            .font_weight(self.style.weight)
            .line_height(relative(1.))
            .text_color(self.style.color)
            .child(text.into())
    }

    fn unit(&self, text: impl Into<SharedString>) -> Div {
        div()
            .flex_none()
            .mb(px(self.lift))
            .font_family(font::TEXT)
            .text_size(px(self.unit_size))
            .font_weight(FontWeight::MEDIUM)
            .line_height(relative(1.))
            .text_color(self.style.unit_color)
            .child(text.into())
    }

    fn row(&self) -> Div {
        div().flex().items_end().flex_none().gap(px(self.gap))
    }

    /// Les heures : le français sépare les milliers d'un écart de mise en
    /// page, plus étroit que l'espace de la fonte numérique.
    fn hours(&self, hours: u64, lang: Lang) -> Div {
        let group_gap = px((self.size * 0.16).round().max(2.));
        let text = number(hours, lang);
        let groups: Vec<_> = if lang == Lang::Fr {
            text.split(NBSP).map(str::to_owned).collect()
        } else {
            vec![text]
        };
        div()
            .flex()
            .items_end()
            .gap(group_gap)
            .children(groups.into_iter().map(|group| self.num(group)))
    }
}

/// La durée `value`, nommée `id` pour les technologies d'assistance, qui la
/// lisent en toutes lettres.
pub fn duration(
    id: impl Into<ElementId>,
    value: Duration,
    style: &DurationStyle,
    i18n: &I18n,
) -> Stateful<Div> {
    let pieces = Pieces::new(*style);
    let parts = DurationParts::of(value);
    let mut row = pieces.row();
    let mut first_digit = '0';
    match parts {
        DurationParts::Zero => {
            row = row.child(pieces.num("0")).child(pieces.unit("min"));
        }
        DurationParts::UnderMinute => {
            first_digit = '1';
            let less_than = if style.compact {
                Text::ChartLessThan
            } else {
                Text::DurationLessThan
            };
            row = row
                .child(pieces.unit(i18n.text(less_than)))
                .child(pieces.num("1"))
                .child(pieces.unit("min"));
        }
        DurationParts::Minutes(minutes) => {
            first_digit = minutes.to_string().chars().next().unwrap_or('0');
            row = row
                .child(pieces.num(minutes.to_string()))
                .child(pieces.unit("min"));
        }
        DurationParts::HoursMinutes { hours, minutes } => {
            first_digit = hours.to_string().chars().next().unwrap_or('0');
            row = row
                .child(pieces.hours(hours, i18n.lang()))
                .child(pieces.unit("h"))
                .child(pieces.num(format!("{minutes:02}")));
        }
    }
    let shift = if style.optical && !matches!(parts, DurationParts::UnderMinute) {
        pieces.size * if first_digit == '1' { 0.07 } else { 0.045 }
    } else {
        0.
    };
    row.id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(i18n.duration_spoken(value)))
        .ml(px(-shift.round()))
}

/// La valeur d'une barre d'un graphique dont un jour atteint 100 h : des
/// heures arrondies sans unité (« 161 », « 0 », « < 1 »), l'unité étant dite
/// une fois au-dessus du graphique ; la durée exacte reste dans l'infobulle et
/// le texte lu (design-system.md, section 4, « Barres »).
pub fn rounded_hours(
    id: impl Into<ElementId>,
    value: Duration,
    style: &DurationStyle,
    i18n: &I18n,
) -> Stateful<Div> {
    let pieces = Pieces::new(*style);
    let minutes = value.as_secs() / 60;
    let row = pieces.row();
    let row = if value.is_zero() {
        row.child(pieces.num("0"))
    } else if minutes < 30 {
        row.child(pieces.unit(i18n.text(Text::ChartLessThan)))
            .child(pieces.num("1"))
    } else {
        row.child(pieces.hours((minutes + 30) / 60, i18n.lang()))
    };
    row.id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(i18n.duration_spoken(value)))
}

/// Ce qu'il faut ajouter sous une valeur de corps `small` pour que sa ligne
/// de base rejoigne celle d'une valeur de corps `big`, toutes deux posées
/// au bas d'une même boîte (fiche d'un jeu).
pub fn baseline_offset(big: Pixels, small: Pixels) -> Pixels {
    let gap: f32 = (big - small).into();
    px((gap * baseline(font::NUMERIC_ASCENT, font::NUMERIC_DESCENT)).round())
}

/// Un nombre dans la fonte des chiffres, milliers séparés comme une durée :
/// « 12 048 ».
pub fn numeral(
    id: impl Into<ElementId>,
    value: u64,
    style: &DurationStyle,
    i18n: &I18n,
) -> Stateful<Div> {
    let pieces = Pieces::new(*style);
    pieces
        .row()
        .child(pieces.hours(value, i18n.lang()))
        .id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(number(value, i18n.lang())))
}

/// Un temps compté par un autre que nous : la durée entière sous une heure
/// (« 0 h » ne dirait rien), sinon l'heure arrondie, « 118 h ».
pub fn approximate(
    id: impl Into<ElementId>,
    value: Duration,
    style: &DurationStyle,
    i18n: &I18n,
) -> Stateful<Div> {
    let minutes = value.as_secs() / 60;
    if minutes < 60 {
        return duration(id, value, style, i18n);
    }
    let hours = (minutes + 30) / 60;
    let pieces = Pieces::new(*style);
    pieces
        .row()
        .child(pieces.hours(hours, i18n.lang()))
        .child(pieces.unit("h"))
        .id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(i18n.count(Counted::SpokenHours, hours)))
}
