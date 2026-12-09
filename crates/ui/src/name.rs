//! Un nom de jeu : une ligne, coupé par la fin quand la place manque, avec son
//! nom complet en infobulle, et seulement alors (DESIGN.md, règles 13 et 20).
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

/// Le nom, dans la place que son parent lui laisse. `below` : l'élément sous
/// lequel passe l'infobulle, s'il n'est pas le nom lui-même.
pub fn name_label(
    id: impl Into<ElementId>,
    name: &str,
    style: NameStyle,
    below: Option<BoundsCell>,
) -> Stateful<Div> {
    let name = SharedString::from(name.to_owned());
    let full = name.clone();
    let label = div()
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
        .child(name);
    let anchor = Anchor {
        below,
        ..Anchor::start()
    };
    with_tooltip(label, anchor, move |window, bounds| {
        let cut =
            text_width(window, &full, style.size, style.weight) > bounds.size.width + gpui::px(0.5);
        cut.then(|| full.clone())
    })
}
