//! Infobulle (design-system.md, section 4), dessinée par l'app plutôt que
//! prise à `gpui-component` : celle-ci veut un `Root` autour de la fenêtre, le
//! thème de cette bibliothèque et deux glissements animés (150 et 200 ms) hors
//! des animations retenues par le design system.
//!
//! GPUI pose une infobulle contre le curseur. Celle-ci s'ancre à l'élément :
//! sous lui, à 4 px, à 8 px au moins des bords de la fenêtre, donc sans
//! recouvrir ni le contrôle survolé ni le texte voisin. Pour cela, l'élément
//! mesure ses bornes à la mise en page, et l'infobulle, un point de taille
//! nulle posé par GPUI contre le curseur, dessine son cadre décalé à l'endroit
//! voulu.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Bounds, BoxShadow, Context, Div, Font, FontFeatures, FontStyle,
    FontWeight, IntoElement, ParentElement as _, Pixels, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas, div, point, px,
    relative,
};

use crate::appearance::Appearance;
use crate::theme::{font, motion, radius, space, type_size};

/// Les bornes d'un élément, mesurées à la mise en page.
pub type BoundsCell = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Une zone invisible de la taille de son parent, qui doit être `relative`,
/// et qui note ses bornes dans `cell`.
pub fn measure(cell: &BoundsCell) -> impl IntoElement + use<> {
    let cell = Rc::clone(cell);
    canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// Quel bord de l'infobulle suit quel bord de l'élément.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Son bord gauche sur celui de l'élément.
    Start,
    /// Son bord droit sur celui de l'élément, pour un contrôle collé à la marge.
    End,
}

/// Où l'infobulle se pose.
#[derive(Clone)]
pub struct Anchor {
    pub align: Align,
    /// Elle passe sous cet élément plutôt que sous celui qu'elle décrit : le
    /// nom du bandeau a son infobulle sous le bandeau.
    pub below: Option<BoundsCell>,
}

impl Anchor {
    pub fn start() -> Anchor {
        Anchor {
            align: Align::Start,
            below: None,
        }
    }

    pub fn end() -> Anchor {
        Anchor {
            align: Align::End,
            below: None,
        }
    }
}

const GAP: Pixels = px(4.);
const WINDOW_MARGIN: Pixels = px(8.);
const MAX_WIDTH: Pixels = px(360.);

fn text_run(text: &SharedString, weight: FontWeight) -> TextRun {
    TextRun {
        len: text.len(),
        font: Font {
            family: font::TEXT.into(),
            features: FontFeatures::default(),
            fallbacks: None,
            weight,
            style: FontStyle::Normal,
        },
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Largeur d'un texte sur une ligne, dans la fonte du texte.
pub fn text_width(
    window: &Window,
    text: &SharedString,
    size: Pixels,
    weight: FontWeight,
) -> Pixels {
    window
        .text_system()
        .shape_line(text.clone(), size, &[text_run(text, weight)], None)
        .width
}

/// Le nombre de lignes d'un texte coupé à `width`.
fn wrapped_lines(window: &Window, text: &SharedString, size: Pixels, width: Pixels) -> usize {
    window
        .text_system()
        .shape_text(
            text.clone(),
            size,
            &[text_run(text, FontWeight::NORMAL)],
            Some(width),
            None,
        )
        .map(|lines| {
            lines
                .iter()
                .map(|line| line.wrap_boundaries().len() + 1)
                .sum()
        })
        .unwrap_or(1)
}

/// Donne à `element` une infobulle ancrée. `text` décide, au moment d'ouvrir
/// l'infobulle, du texte à dire (ou de rien dire) selon les bornes de
/// l'élément.
pub fn with_tooltip(
    element: Stateful<Div>,
    anchor: Anchor,
    text: impl Fn(&Window, Bounds<Pixels>) -> Option<SharedString> + 'static,
) -> Stateful<Div> {
    let own = BoundsCell::default();
    let measuring = measure(&own);
    element
        .relative()
        .child(measuring)
        .tooltip_show_delay(motion::TOOLTIP_DELAY)
        .tooltip(move |window: &mut Window, cx: &mut App| -> AnyView {
            let placed = own.get().and_then(|bounds| {
                let text = text(window, bounds)?;
                let floor = anchor
                    .below
                    .as_ref()
                    .and_then(|b| b.get())
                    .unwrap_or(bounds);
                Some(Tooltip::placed(
                    text,
                    bounds,
                    floor,
                    anchor.align,
                    window,
                    cx,
                ))
            });
            match placed {
                Some(tooltip) => cx.new(|_| tooltip).into(),
                None => cx.new(|_| NoTooltip).into(),
            }
        })
}

/// Infobulle vide : rien ne s'affiche, ni cadre ni ombre.
struct NoTooltip;

impl Render for NoTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub struct Tooltip {
    text: SharedString,
    width: Pixels,
    /// Décalage du cadre depuis le point que GPUI pose contre le curseur.
    dx: Pixels,
    dy: Pixels,
}

/// Le haut du cadre : sous `floor_bottom`, ou, si le bas dépasserait la
/// fenêtre moins sa marge, au-dessus de l'élément (bas = `element_top` - 4 px).
fn top_of(floor_bottom: Pixels, element_top: Pixels, height: Pixels, window: Pixels) -> Pixels {
    let below = floor_bottom + GAP;
    if below + height > window - WINDOW_MARGIN {
        element_top - GAP - height
    } else {
        below
    }
}

impl Tooltip {
    fn placed(
        text: SharedString,
        element: Bounds<Pixels>,
        floor: Bounds<Pixels>,
        align: Align,
        window: &Window,
        cx: &App,
    ) -> Tooltip {
        let _ = cx;
        let frame = space::S2 * 2. + px(2.);
        let width =
            (text_width(window, &text, type_size::SMALL, FontWeight::NORMAL) + frame + px(1.))
                .min(MAX_WIDTH);
        let viewport = window.viewport_size().width;
        let left = match align {
            Align::Start => element.left(),
            Align::End => element.right() - width,
        };
        let left = left
            .min(viewport - WINDOW_MARGIN - width)
            .max(WINDOW_MARGIN);
        // Elle reste dans la fenêtre : si le bas ne tient pas, elle se pose au
        // -dessus de l'élément, à 4 px.
        let lines = wrapped_lines(window, &text, type_size::SMALL, width - frame - px(1.));
        let height =
            type_size::SMALL * type_size::LINE_HEIGHT_TEXT * lines as f32 + space::S1 * 2. + px(2.);
        let top = top_of(
            floor.bottom(),
            element.top(),
            height,
            window.viewport_size().height,
        );
        // GPUI pose le point à 1 px du curseur.
        let origin = window.mouse_position() + point(px(1.), px(1.));
        Tooltip {
            text,
            width,
            dx: left - origin.x,
            dy: top - origin.y,
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        div().relative().size_0().child(
            div()
                .absolute()
                .left(self.dx)
                .top(self.dy)
                .w(self.width)
                .px(space::S2)
                .py(space::S1)
                .rounded(radius::MD)
                .border_1()
                .border_color(colors.border_strong)
                .bg(colors.bg_raised)
                .text_color(colors.text_primary)
                .font_family(font::TEXT)
                .text_size(type_size::SMALL)
                .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                .shadow(vec![BoxShadow {
                    color: colors.shadow.into(),
                    offset: point(px(0.), px(8.)),
                    blur_radius: px(24.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .child(self.text.clone()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_goes_below_unless_it_would_leave_the_window() {
        let (window, height) = (px(600.), px(40.));
        // Sous l'élément, à 4 px.
        assert_eq!(top_of(px(100.), px(80.), height, window), px(104.));
        // Le bas touche la marge de 8 px : encore dessous.
        assert_eq!(top_of(px(548.), px(520.), height, window), px(552.));
        // Un pixel de plus : au-dessus de l'élément, son bas à 4 px du haut.
        assert_eq!(top_of(px(549.), px(520.), height, window), px(476.));
    }
}
