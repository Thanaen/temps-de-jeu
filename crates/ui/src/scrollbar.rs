//! Barre de défilement dessinée par l'app : GPUI fait défiler mais n'en
//! dessine pas (design-system.md, section 7). Pouce de 8 px en `data_bar`,
//! `text_secondary` au survol et pendant qu'on le tire, dans une zone
//! cliquable de 16 px collée au bord droit.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, Div, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, fill, point, px, size,
};

use crate::theme::{Colors, radius, size as metrics};

/// Hauteur minimale du pouce : il reste attrapable avec un très long contenu.
const MIN_THUMB: f32 = 32.;

/// Ce que la souris fait de la barre, partagé entre deux images.
#[derive(Clone, Default)]
pub struct ScrollbarState(Rc<Cell<Mouse>>);

#[derive(Clone, Copy, Default)]
struct Mouse {
    hovered: bool,
    /// Distance entre le haut du pouce et le point saisi, pendant qu'on le tire.
    grab: Option<f32>,
}

/// Position du pouce dans la piste : `(haut, hauteur)`, ou `None` quand tout
/// le contenu tient. `offset` est négatif quand on a défilé, comme dans GPUI.
fn thumb(track: f32, max_offset: f32, offset: f32) -> Option<(f32, f32)> {
    if max_offset <= 0. || track <= 0. {
        return None;
    }
    let len = (track * track / (track + max_offset))
        .max(MIN_THUMB)
        .min(track);
    let progress = (-offset / max_offset).clamp(0., 1.);
    Some((progress * (track - len), len))
}

/// Défilement qui correspond à un haut de pouce donné.
fn offset_for_thumb_top(track: f32, len: f32, max_offset: f32, top: f32) -> f32 {
    let travel = (track - len).max(f32::EPSILON);
    -(top / travel).clamp(0., 1.) * max_offset
}

/// Zone qui défile d'un bloc, avec sa barre. `content` est le contenu ; il
/// prend la largeur de la zone.
pub fn scroll_area(
    handle: &ScrollHandle,
    state: &ScrollbarState,
    colors: &Colors,
    content: impl IntoElement,
) -> Div {
    let hit = metrics::SCROLLBAR_HIT;
    let drawn = metrics::SCROLLBAR_THUMB;
    let normal = colors.data_bar;
    let active = colors.text_secondary;
    let (handle, state) = (handle.clone(), state.clone());
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .child(
            div()
                .id("scroll-content")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&handle)
                .child(content),
        )
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    paint(
                        bounds,
                        &handle,
                        &state,
                        window,
                        (normal, active),
                        (hit, drawn),
                    );
                },
            )
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(hit),
        )
}

fn paint(
    bounds: Bounds<Pixels>,
    handle: &ScrollHandle,
    state: &ScrollbarState,
    window: &mut Window,
    (normal, active): (gpui::Rgba, gpui::Rgba),
    (hit, drawn): (Pixels, Pixels),
) {
    let track = f32::from(bounds.size.height);
    let geometry = |handle: &ScrollHandle| {
        thumb(
            track,
            f32::from(handle.max_offset().y),
            f32::from(handle.offset().y),
        )
    };
    let Some((top, len)) = geometry(handle) else {
        state.0.set(Mouse::default());
        return;
    };
    let mouse = state.0.get();
    let color = if mouse.hovered || mouse.grab.is_some() {
        active
    } else {
        normal
    };
    let thumb_bounds = Bounds {
        origin: point(bounds.right() - (hit + drawn) / 2., bounds.top() + px(top)),
        size: size(drawn, px(len)),
    };
    let mut quad = fill(thumb_bounds, color);
    quad.corner_radii = (radius::MD).into();
    window.paint_quad(quad);

    let top_of_track = bounds.top();
    let relative = move |position: Point<Pixels>| f32::from(position.y - top_of_track);
    {
        let (handle, state) = (handle.clone(), state.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx: &mut App| {
            if phase != DispatchPhase::Capture
                || event.button != MouseButton::Left
                || !bounds.contains(&event.position)
            {
                return;
            }
            let Some((top, len)) = thumb(
                track,
                f32::from(handle.max_offset().y),
                f32::from(handle.offset().y),
            ) else {
                return;
            };
            let y = relative(event.position);
            let on_thumb = (top..=top + len).contains(&y);
            // Un clic sur la piste centre le pouce sous la souris.
            let grab = if on_thumb { y - top } else { len / 2. };
            state.0.set(Mouse {
                hovered: true,
                grab: Some(grab),
            });
            drag(&handle, track, len, y - grab);
            window.refresh();
            cx.stop_propagation();
        });
    }
    {
        let (handle, state) = (handle.clone(), state.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, _, window, _| {
            let before = state.0.get();
            let Some((top, len)) = thumb(
                track,
                f32::from(handle.max_offset().y),
                f32::from(handle.offset().y),
            ) else {
                return;
            };
            let after = match before.grab {
                Some(grab) if event.dragging() => {
                    drag(&handle, track, len, relative(event.position) - grab);
                    before
                }
                _ => {
                    let y = relative(event.position);
                    Mouse {
                        hovered: bounds.contains(&event.position) && (top..=top + len).contains(&y),
                        grab: None,
                    }
                }
            };
            state.0.set(after);
            if after.hovered != before.hovered || before.grab.is_some() {
                window.refresh();
            }
        });
    }
    let state = state.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, _, window, _| {
        let before = state.0.get();
        if before.grab.is_some() && event.button == MouseButton::Left {
            state.0.set(Mouse {
                hovered: bounds.contains(&event.position),
                grab: None,
            });
            window.refresh();
        }
    });
}

fn drag(handle: &ScrollHandle, track: f32, len: f32, top: f32) {
    let y = offset_for_thumb_top(track, len, f32::from(handle.max_offset().y), top);
    handle.set_offset(point(handle.offset().x, px(y)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_drawn_when_the_content_fits() {
        assert_eq!(thumb(600., 0., 0.), None);
    }

    #[test]
    fn the_thumb_is_proportional_and_travels_the_whole_track() {
        // Contenu deux fois plus haut que la zone : pouce de la moitié.
        let (top, len) = thumb(600., 600., 0.).unwrap();
        assert_eq!((top, len), (0., 300.));
        let (top, len) = thumb(600., 600., -600.).unwrap();
        assert_eq!(top + len, 600.);
        let (top, _) = thumb(600., 600., -300.).unwrap();
        assert_eq!(top, 150.);
    }

    #[test]
    fn a_very_long_content_keeps_a_thumb_to_grab() {
        let (_, len) = thumb(600., 600_000., 0.).unwrap();
        assert_eq!(len, MIN_THUMB);
    }

    #[test]
    fn dragging_the_thumb_to_its_ends_reaches_the_ends_of_the_content() {
        let (_, len) = thumb(600., 600., 0.).unwrap();
        assert_eq!(offset_for_thumb_top(600., len, 600., 0.), 0.);
        assert_eq!(offset_for_thumb_top(600., len, 600., 600. - len), -600.);
        assert_eq!(offset_for_thumb_top(600., len, 600., 9999.), -600.);
        assert_eq!(offset_for_thumb_top(600., len, 600., -50.), 0.);
    }
}
