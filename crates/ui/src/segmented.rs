//! Contrôle segmenté (design-system.md, section 4) : cadre `bg_raised` de
//! 32 px, contour `border_subtle` ; le segment actif a un fond
//! `border_strong` et un contour `data_bar`, pas l'accent, réservé au
//! présent. Il se lit sans la couleur du texte. Chaque segment est un bouton
//! « enfoncé » ou non pour un lecteur d'écran, sa zone de clic prend toute
//! la hauteur du cadre, et son anneau de focus lui est collé.
//!
//! Au clavier, le groupe est un seul arrêt de tabulation, sur le segment
//! actif ; les flèches gauche et droite choisissent le segment voisin et lui
//! passent le focus : la sélection suit le focus (DESIGN.md, règle 10).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Div, FocusHandle, FontWeight, InteractiveElement as _, KeyDownEvent, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Toggled, Window,
    div, px, relative,
};

use crate::focus::tight_focus_ring;
use crate::theme::{Colors, radius, size, space, type_size};

/// Un segment : sa valeur, son texte et son focus.
pub struct Segment<'a, T> {
    pub value: T,
    pub label: String,
    pub focus: &'a FocusHandle,
}

/// `on_select` reçoit la valeur du segment choisi, même s'il l'était déjà.
pub fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: String,
    segments: Vec<Segment<'_, T>>,
    active: T,
    colors: &Colors,
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let ring = tight_focus_ring(colors);
    let order: Vec<(T, FocusHandle)> = segments
        .iter()
        .map(|segment| (segment.value, segment.focus.clone()))
        .collect();
    let on_arrow = on_select.clone();
    div()
        .id(id)
        .role(Role::Group)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let step: isize = match event.keystroke.key.as_str() {
                "left" => -1,
                "right" => 1,
                _ => return,
            };
            let Some(current) = order.iter().position(|(value, _)| *value == active) else {
                return;
            };
            let Some((value, focus)) = current
                .checked_add_signed(step)
                .and_then(|next| order.get(next))
            else {
                return;
            };
            cx.stop_propagation();
            window.focus(focus, cx);
            on_arrow(*value, window, cx);
        })
        .aria_label(SharedString::from(label))
        .flex()
        .flex_none()
        // L'écart laisse voir l'anneau de focus entier : un segment peint
        // après son voisin le recouvrirait.
        .gap(size::FOCUS_RING)
        .h(size::CONTROL_HEIGHT)
        .bg(colors.bg_raised)
        .border_1()
        .border_color(colors.border_subtle)
        .rounded(radius::MD)
        .children(segments.into_iter().enumerate().map(|(index, segment)| {
            let on = segment.value == active;
            let value = segment.value;
            let focus = segment.focus.clone().tab_stop(on);
            let on_select = on_select.clone();
            let label = SharedString::from(segment.label);
            div()
                .id((id, index))
                .track_focus(&focus)
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .flex()
                .items_center()
                .h_full()
                .px(space::S3)
                .border_1()
                .rounded(radius::MD - px(1.))
                .cursor_pointer()
                .whitespace_nowrap()
                .text_size(type_size::SMALL)
                .font_weight(FontWeight::MEDIUM)
                .line_height(relative(1.))
                .map(|segment| {
                    if on {
                        segment
                            .border_color(colors.data_bar)
                            .bg(colors.border_strong)
                            .text_color(colors.text_primary)
                    } else {
                        // Fond opaque : l'anneau de focus, une ombre
                        // étendue, ne déborde que de 2 px autour.
                        let hover = colors.bg_hover;
                        segment
                            .border_color(gpui::transparent_black())
                            .bg(colors.bg_raised)
                            .text_color(colors.text_secondary)
                            .hover(move |style| style.bg(hover))
                    }
                })
                .focus_visible({
                    let ring = ring.clone();
                    move |style| style.shadow(ring.clone())
                })
                .on_click(move |_, window, cx| on_select(value, window, cx))
                .child(label)
        }))
}
