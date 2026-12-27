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
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, TextRun, Window, canvas,
    div, point, px, relative,
};

use crate::appearance::Appearance;
use crate::theme::{font, motion, radius, space, type_size};

/// Les bornes d'un élément, mesurées à la mise en page.
pub type BoundsCell = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Une zone invisible de la taille de son parent, qui doit être `relative`,
/// et qui note ses bornes dans `cell`.
pub fn measure(cell: &BoundsCell) -> impl IntoElement + use<> {
    measure_bordered(cell, px(0.))
}

/// Comme [`measure`], pour un parent bordé de `border` : une zone absolue
/// se pose à l'intérieur de la bordure, elle en déborde donc d'autant pour
/// noter les bornes du parent bordure comprise.
pub fn measure_bordered(cell: &BoundsCell, border: Pixels) -> impl IntoElement + use<> {
    let cell = Rc::clone(cell);
    canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .top(-border)
        .bottom(-border)
        .left(-border)
        .right(-border)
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
    /// Elle se pose à côté de cet élément, à la hauteur de celui qu'elle
    /// décrit : l'entrée d'un menu a son infobulle à côté du menu, qui ne
    /// cache pas les entrées suivantes.
    pub beside: Option<BoundsCell>,
}

impl Anchor {
    pub fn start() -> Anchor {
        Anchor {
            align: Align::Start,
            below: None,
            beside: None,
        }
    }

    pub fn end() -> Anchor {
        Anchor {
            align: Align::End,
            below: None,
            beside: None,
        }
    }

    /// À côté de `menu`, à la hauteur de l'entrée décrite.
    pub fn beside(menu: &BoundsCell) -> Anchor {
        Anchor {
            beside: Some(Rc::clone(menu)),
            ..Anchor::start()
        }
    }
}

const GAP: Pixels = px(4.);
/// Écart entre un menu et l'infobulle posée à côté.
const BESIDE_GAP: Pixels = px(8.);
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

/// Donne à `element` une infobulle ancrée. `text` décide, à chaque image où
/// l'infobulle est ouverte, du texte à dire (ou de rien dire) selon les bornes
/// de l'élément : un élément fait de plusieurs parties n'a qu'une infobulle,
/// qui suit le pointeur de l'une à l'autre si chaque partie se redessine au
/// survol. L'infobulle ouverte garde le `text` de son ouverture. GPUI ne
/// montre que l'infobulle la plus intérieure : une partie qui a la sienne
/// masque celle de l'élément, même quand elle ne dit rien.
pub fn with_tooltip(
    element: Stateful<Div>,
    anchor: Anchor,
    text: impl Fn(&Window, Bounds<Pixels>) -> Option<SharedString> + 'static,
) -> Stateful<Div> {
    let own = BoundsCell::default();
    let measuring = measure(&own);
    let frame = Rc::new(move |window: &Window| {
        let bounds = own.get()?;
        let text = text(window, bounds)?;
        let floor = anchor
            .below
            .as_ref()
            .and_then(|b| b.get())
            .unwrap_or(bounds);
        let place = match anchor.beside.as_ref().and_then(|b| b.get()) {
            Some(menu) => Place::Beside(menu),
            None => Place::Below {
                floor,
                align: anchor.align,
            },
        };
        Some(Frame::placed(text, bounds, place, window))
    });
    element
        .relative()
        .child(measuring)
        .tooltip_show_delay(motion::TOOLTIP_DELAY)
        .tooltip(move |window: &mut Window, cx: &mut App| -> AnyView {
            let tooltip = Tooltip {
                frame: frame.clone(),
                // GPUI pose le point à 1 px du curseur et l'y laisse.
                origin: window.mouse_position() + point(px(1.), px(1.)),
            };
            cx.new(|_| tooltip).into()
        })
}

/// Le cadre à dessiner ; aucun : rien ne s'affiche, ni cadre ni ombre.
type FrameFn = Rc<dyn Fn(&Window) -> Option<Frame>>;

struct Tooltip {
    frame: FrameFn,
    /// Le point que GPUI a posé contre le curseur à l'ouverture.
    origin: Point<Pixels>,
}

/// Le cadre de l'infobulle, dans la fenêtre.
struct Frame {
    text: SharedString,
    width: Pixels,
    left: Pixels,
    top: Pixels,
}

/// Où se pose le cadre.
#[derive(Clone, Copy)]
enum Place {
    /// Sous `floor`, un bord sur celui de l'élément.
    Below { floor: Bounds<Pixels>, align: Align },
    /// À gauche du menu, à 8 px, à la hauteur de l'élément ; à droite s'il
    /// manque de place.
    Beside(Bounds<Pixels>),
}

/// Le bord gauche d'un cadre de `width` posé à côté d'un menu : à gauche,
/// son bord droit à 8 px du menu ; à droite si la fenêtre n'a pas la place.
fn beside_left(menu: Bounds<Pixels>, width: Pixels, viewport: Pixels) -> Pixels {
    let left = menu.left() - BESIDE_GAP - width;
    if left >= WINDOW_MARGIN {
        left
    } else {
        (menu.right() + BESIDE_GAP).min(viewport - WINDOW_MARGIN - width)
    }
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

impl Frame {
    fn placed(text: SharedString, element: Bounds<Pixels>, place: Place, window: &Window) -> Frame {
        let frame = space::S2 * 2. + px(2.);
        let width =
            (text_width(window, &text, type_size::SMALL, FontWeight::NORMAL) + frame + px(1.))
                .min(MAX_WIDTH);
        let viewport = window.viewport_size();
        let lines = wrapped_lines(window, &text, type_size::SMALL, width - frame - px(1.));
        let height =
            type_size::SMALL * type_size::LINE_HEIGHT_TEXT * lines as f32 + space::S1 * 2. + px(2.);
        let (left, top) = match place {
            Place::Below { floor, align } => {
                let left = match align {
                    Align::Start => element.left(),
                    Align::End => element.right() - width,
                };
                let left = left
                    .min(viewport.width - WINDOW_MARGIN - width)
                    .max(WINDOW_MARGIN);
                // Elle reste dans la fenêtre : si le bas ne tient pas, elle se
                // pose au-dessus de l'élément, à 4 px.
                let top = top_of(floor.bottom(), element.top(), height, viewport.height);
                (left, top)
            }
            Place::Beside(menu) => {
                let top = element
                    .top()
                    .min(viewport.height - WINDOW_MARGIN - height)
                    .max(WINDOW_MARGIN);
                (beside_left(menu, width, viewport.width), top)
            }
        };
        Frame {
            text,
            width,
            left,
            top,
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        let frame = (self.frame)(window);
        div().relative().size_0().children(frame.map(|frame| {
            div()
                .debug_selector(|| "tooltip".to_owned())
                .absolute()
                .left(frame.left - self.origin.x)
                .top(frame.top - self.origin.y)
                .w(frame.width)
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
                .child(frame.text)
        }))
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

    /// Une entrée de menu a son infobulle à côté du menu, à gauche, son
    /// bord droit à 8 px du menu ; à droite si la place manque à gauche.
    #[test]
    fn a_menu_tooltip_sits_beside_the_menu() {
        let menu =
            |left: f32| Bounds::new(point(px(left), px(100.)), gpui::size(px(240.), px(200.)));
        assert_eq!(beside_left(menu(600.), px(180.), px(1200.)), px(412.));
        // 8 px de marge à gauche : encore à gauche.
        assert_eq!(beside_left(menu(196.), px(180.), px(1200.)), px(8.));
        // Un pixel de moins : à droite du menu.
        assert_eq!(beside_left(menu(195.), px(180.), px(1200.)), px(443.));
    }
}
