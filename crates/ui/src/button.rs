//! Bouton secondaire (design-system.md, section 4) : 32 px de haut, fond
//! `bg_raised`, contour `border_strong`, texte de 13 px en 500, `bg_hover`
//! au survol. Entrée et Espace y deviennent un clic (GPUI). Un bouton
//! d'icône est carré, son nom en infobulle ; désactivé, il passe à 45 %
//! d'opacité, ne se clique plus et sort de l'ordre de tabulation.

use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, InteractiveElement as _,
    ParentElement as _, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::focus::focus_ring;
use crate::icon::Icon;
use crate::theme::{Colors, radius, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// `background` est le fond sur lequel le bouton pose, pour la marge de
/// l'anneau de focus.
pub fn secondary_button(
    id: impl Into<ElementId>,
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

/// Un bouton secondaire carré qui ne montre qu'une icône : « Mois
/// précédent ». `on_click` est `None` quand il est désactivé.
pub fn icon_button(
    id: &'static str,
    icon: Icon,
    label: String,
    focus: &FocusHandle,
    colors: &Colors,
    on_click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> Stateful<Div> {
    let ring = focus_ring(colors, colors.bg_app);
    let label = SharedString::from(label);
    let enabled = on_click.is_some();
    let focus = focus.clone().tab_stop(enabled);
    let button = div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .track_focus(&focus)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .size(size::CONTROL_HEIGHT)
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::MD)
        .border_1()
        .border_color(colors.border_strong)
        .bg(colors.bg_raised)
        .focus_visible(move |style| style.shadow(ring))
        .child(icon.element(gpui::px(16.), colors.text_primary));
    let button = match on_click {
        Some(on_click) => button
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_hover))
            .on_click(on_click),
        None => button.opacity(0.45),
    };
    with_tooltip(button, Anchor::start(), move |_, _| Some(label.clone()))
}
