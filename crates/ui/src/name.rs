//! Un nom de jeu : une ligne, coupé par la fin quand la place manque, avec son
//! nom complet en infobulle, et seulement alors (DESIGN.md, règles 13 et 20).
//!
//! GPUI ne dit pas si un texte est coupé. Une zone transparente de la taille
//! de la boîte mesure sa largeur à la mise en page ; l'infobulle compare cette
//! largeur à celle du texte écrit en entier, au moment où elle s'ouvre.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Div, ElementId, Font, FontFeatures, FontStyle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Rgba, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div, px,
    relative,
};

use crate::theme::{font, motion};
use crate::tooltip::tooltip;

pub struct NameStyle {
    pub size: Pixels,
    pub weight: FontWeight,
    pub color: Rgba,
}

/// Infobulle vide : rien ne s'affiche, ni cadre ni ombre.
struct NoTooltip;

impl Render for NoTooltip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

fn is_cut(
    name: &SharedString,
    style: &NameStyle,
    box_width: Option<Pixels>,
    window: &Window,
) -> bool {
    let Some(box_width) = box_width else {
        return false;
    };
    let run = TextRun {
        len: name.len(),
        font: Font {
            family: font::TEXT.into(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight: style.weight,
            style: FontStyle::Normal,
        },
        color: style.color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(name.clone(), style.size, &[run], None);
    shaped.width > box_width + px(0.5)
}

/// Le nom, dans la place que son parent lui laisse.
pub fn name_label(id: impl Into<ElementId>, name: &str, style: &NameStyle) -> Stateful<Div> {
    let name = SharedString::from(name.to_owned());
    let width: Rc<Cell<Option<Pixels>>> = Rc::default();
    let measured = Rc::clone(&width);
    let (shown, for_tip, tip_style) = (
        name.clone(),
        name.clone(),
        NameStyle {
            size: style.size,
            weight: style.weight,
            color: style.color,
        },
    );
    div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .font_family(font::TEXT)
        .text_size(style.size)
        .font_weight(style.weight)
        .line_height(relative(1.35))
        .text_color(style.color)
        .child(shown)
        .child(
            canvas(
                move |bounds, _, _| measured.set(Some(bounds.size.width)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .tooltip_show_delay(motion::TOOLTIP_DELAY)
        .tooltip(move |window: &mut Window, cx: &mut App| -> AnyView {
            if is_cut(&for_tip, &tip_style, width.get(), window) {
                tooltip(for_tip.clone())(window, cx)
            } else {
                cx.new(|_| NoTooltip).into()
            }
        })
}
