//! Bouton secondaire (design-system.md, section 4) : 32 px de haut, fond
//! `bg_raised`, contour `border_strong`, texte de 13 px en 500, `bg_hover`
//! au survol. Entrée et Espace y deviennent un clic (GPUI).

use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, ParentElement as _,
    Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::focus::focus_ring;
use crate::theme::{Colors, radius, size, space, type_size};

/// `background` est le fond sur lequel le bouton pose, pour la marge de
/// l'anneau de focus.
pub fn secondary_button(
    id: &'static str,
    label: String,
    focus: &FocusHandle,
    background: Rgba,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let ring = focus_ring(colors, background);
    let label = SharedString::from(label);
    div()
        .id(id)
        .track_focus(focus)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .h(size::CONTROL_HEIGHT)
        .px(space::S3)
        .flex()
        .items_center()
        .rounded(radius::MD)
        .border_1()
        .border_color(colors.border_strong)
        .bg(colors.bg_raised)
        .hover(|style| style.bg(colors.bg_hover))
        .focus_visible(move |style| style.shadow(ring))
        .cursor_pointer()
        .whitespace_nowrap()
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.text_primary)
        .on_click(on_click)
        .child(label)
}
