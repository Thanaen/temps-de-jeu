//! Un nom de jeu : une ligne, coupé par la fin quand la place manque, avec son
//! nom complet en infobulle, et seulement alors (DESIGN.md, règles 13 et 20).
//! Un nom d'exécutable est coupé au milieu, pour garder sa fin.
//!
//! GPUI ne dit pas si un texte est coupé. L'élément mesure sa largeur à la mise
//! en page ; l'infobulle compare cette largeur à celle du texte écrit en
//! entier, au moment où elle s'ouvre.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Pixels, Rgba,
    SharedString, Stateful, Styled as _, div, relative,
};

use crate::theme::font;
use crate::tooltip::{Anchor, BoundsCell, text_width, with_tooltip};

#[derive(Clone, Copy)]
pub struct NameStyle {
    pub size: Pixels,
    pub weight: FontWeight,
    pub color: Rgba,
    /// Interligne, en fraction du corps.
    pub line_height: f32,
}

/// Au-delà de ces caractères, un nom d'exécutable est coupé au milieu.
const MIDDLE_CUT_MAX: usize = 44;
/// Ce qui reste de sa fin, qui distingue souvent deux programmes.
const MIDDLE_CUT_TAIL: usize = 14;

/// Un nom d'exécutable de 44 caractères au plus : au-delà, le milieu laisse
/// place à « … » et ses 14 derniers caractères restent (maquettes,
/// `midTrunc`).
pub fn middle_cut(name: &str) -> String {
    let count = name.chars().count();
    if count <= MIDDLE_CUT_MAX {
        return name.to_owned();
    }
    let head = MIDDLE_CUT_MAX - MIDDLE_CUT_TAIL - 1;
    let start: String = name.chars().take(head).collect();
    let end: String = name.chars().skip(count - MIDDLE_CUT_TAIL).collect();
    format!("{start}…{end}")
}

/// Au-delà de ces caractères, un nom de jeu est coupé par la fin dans un
/// message (maquettes, `cut`).
const MESSAGE_CUT_MAX: usize = 32;

/// Un nom de jeu tel qu'un message l'écrit : 32 caractères au plus, la fin
/// laissant place à « … », sans espace avant lui.
pub fn message_cut(name: &str) -> String {
    if name.chars().count() <= MESSAGE_CUT_MAX {
        return name.to_owned();
    }
    let head: String = name.chars().take(MESSAGE_CUT_MAX - 1).collect();
    format!("{}…", head.trim_end())
}

/// Le nom, dans la place que son parent lui laisse. `below` : l'élément sous
/// lequel passe l'infobulle, s'il n'est pas le nom lui-même.
pub fn name_label(
    id: impl Into<ElementId>,
    name: &str,
    style: NameStyle,
    below: Option<BoundsCell>,
) -> Stateful<Div> {
    let name = SharedString::from(name.to_owned());
    label(id, name.clone(), name, style, below)
}

/// Un texte qui résume `full`, dit en infobulle.
pub fn short_label(
    id: impl Into<ElementId>,
    shown: String,
    full: String,
    style: NameStyle,
) -> Stateful<Div> {
    label(id, shown.into(), full.into(), style, None)
}

/// Un nom d'exécutable, coupé au milieu ([`middle_cut`]), puis par la fin si
/// la place manque encore ; son nom complet en infobulle s'il est coupé.
pub fn program_label(id: impl Into<ElementId>, name: &str, style: NameStyle) -> Stateful<Div> {
    label(
        id,
        SharedString::from(middle_cut(name)),
        SharedString::from(name.to_owned()),
        style,
        None,
    )
}

/// Une entrée de menu, coupée par la fin si la place manque : l'infobulle,
/// posée à côté du menu `menu`, dit alors `full`, le nom seul sans le verbe
/// de l'entrée (« Prototype Lumen », pas « Séparer Prototype Lumen » :
/// DESIGN.md, règle 13).
pub fn menu_label(
    id: impl Into<ElementId>,
    shown: &str,
    full: &str,
    style: NameStyle,
    menu: &BoundsCell,
) -> Stateful<Div> {
    let shown = SharedString::from(shown.to_owned());
    let full = SharedString::from(full.to_owned());
    let written = shown.clone();
    with_tooltip(
        line(id, shown, style),
        Anchor::beside(menu),
        move |window, bounds| {
            let cut = text_width(window, &written, style.size, style.weight)
                > bounds.size.width + gpui::px(0.5);
            cut.then(|| full.clone())
        },
    )
}

/// Le texte sur une ligne, coupé par la fin.
pub(crate) fn line(
    id: impl Into<ElementId>,
    shown: SharedString,
    style: NameStyle,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .font_family(font::TEXT)
        .text_size(style.size)
        .font_weight(style.weight)
        .line_height(relative(style.line_height))
        .text_color(style.color)
        .child(shown)
}

fn label(
    id: impl Into<ElementId>,
    shown: SharedString,
    full: SharedString,
    style: NameStyle,
    below: Option<BoundsCell>,
) -> Stateful<Div> {
    let written = shown.clone();
    let label = line(id, shown, style);
    let anchor = Anchor {
        below,
        ..Anchor::start()
    };
    with_tooltip(label, anchor, move |window, bounds| {
        let cut = written != full
            || text_width(window, &written, style.size, style.weight)
                > bounds.size.width + gpui::px(0.5);
        cut.then(|| full.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_executable_name_keeps_its_start_and_its_end() {
        let short = "TerraNova.x86_64";
        assert_eq!(middle_cut(short), short);
        let exact = "a".repeat(44);
        assert_eq!(middle_cut(&exact), exact);
        let long = "Chroniques-d-Alderia-L-Heritage-des-Sept-Couronnes-Win64-Shipping.exe";
        let cut = middle_cut(long);
        assert_eq!(cut, "Chroniques-d-Alderia-L-Herita…4-Shipping.exe");
        assert_eq!(cut.chars().count(), 44);
    }

    #[test]
    fn a_long_game_name_is_cut_at_32_characters_in_a_message() {
        let exact = "a".repeat(32);
        assert_eq!(message_cut(&exact), exact);
        let long = "Chroniques d’Aldéria : L’Héritage des Sept Couronnes";
        assert_eq!(message_cut(long), "Chroniques d’Aldéria : L’Hérita…");
        // L'espace d'avant la coupure ne reste pas devant « … ».
        assert_eq!(
            message_cut(&format!("{} bcd", "a".repeat(30))),
            format!("{}…", "a".repeat(30))
        );
    }
}
