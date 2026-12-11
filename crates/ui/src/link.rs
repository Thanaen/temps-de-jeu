//! Un lien : texte de 13 px en 500 et chevron, ou une ligne qui en tient lieu.
//! Cible de 32 px de haut, `text_secondary` au repos et `text_primary` au
//! survol, texte et chevron ensemble. L'anneau de focus (design-system.md,
//! section 4) laisse 4 px d'air entre le texte et lui : le lien déborde de
//! 4 px de chaque côté en marge négative, et le texte ne bouge pas.

use gpui::{
    App, ClickEvent, Div, FocusHandle, FontWeight, InteractiveElement as _, ParentElement as _,
    Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, px,
};

use crate::focus::focus_ring;
use crate::icon::Icon;
use crate::theme::{Colors, radius, size, space, type_size};

/// La cible d'un lien : focus, anneau, curseur, clic. Le contenu et la mise
/// en page sont à l'appelant ; ses enfants peuvent suivre le survol du lien
/// avec `group_hover(id, …)`. `background` est le fond sur lequel le lien
/// pose, pour la marge de l'anneau. `on_click` s'écrit `cx.listener(…)`.
pub fn link(
    id: &'static str,
    focus: &FocusHandle,
    background: Rgba,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let ring = focus_ring(colors, background);
    gpui::div()
        .id(id)
        .group(id)
        .track_focus(focus)
        .role(Role::Link)
        .flex()
        .items_center()
        .gap(space::S1)
        .px(space::S1)
        .mx(-space::S1)
        .rounded(radius::MD)
        .cursor_pointer()
        .whitespace_nowrap()
        .focus_visible(move |style| style.shadow(ring))
        .on_click(on_click)
}

/// Un lien de texte suivi d'un chevron, sur une ligne de 32 px.
pub fn text_link(
    id: &'static str,
    label: String,
    icon: Icon,
    focus: &FocusHandle,
    background: Rgba,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (rest, hover) = (colors.text_secondary, colors.text_primary);
    let label = SharedString::from(label);
    link(id, focus, background, colors, on_click)
        // Le retrait du chevron rétrécit déjà la boîte à droite : sans marge
        // négative de ce côté, le texte et le chevron restent à leur place.
        .mr(px(0.))
        .aria_label(label.clone())
        .h(size::CONTROL_HEIGHT)
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(rest)
        .hover(move |style| style.text_color(hover))
        .child(label)
        .child(
            // Le chevron a 5 px de jeu de chaque côté dans sa boîte de 14 px : sans
            // ce retrait, l'anneau serait plus large à droite qu'à gauche.
            icon.element(px(14.), rest)
                .mr(px(-4.))
                .group_hover(id, move |style| style.text_color(hover)),
        )
}

/// « ← Jeux » : la flèche avant le texte, sur une ligne de 32 px.
pub fn back_link(
    id: &'static str,
    label: String,
    focus: &FocusHandle,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (rest, hover) = (colors.text_secondary, colors.text_primary);
    let label = SharedString::from(label);
    link(id, focus, colors.bg_app, colors, on_click)
        .aria_label(label.clone())
        .self_start()
        .gap(space::S2)
        .h(size::CONTROL_HEIGHT)
        .text_size(type_size::SMALL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(rest)
        .hover(move |style| style.text_color(hover))
        .child(
            Icon::Back
                .element(px(16.), rest)
                .group_hover(id, move |style| style.text_color(hover)),
        )
        .child(label)
}

/// « et 4 autres jeux cette semaine », « Les 31 sessions » : déplie la
/// liste sur place.
pub fn expander(
    id: &'static str,
    text: String,
    open: bool,
    focus: &FocusHandle,
    colors: &Colors,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let icon = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    text_link(id, text, icon, focus, colors.bg_app, colors, on_click)
        .role(Role::Button)
        .aria_expanded(open)
        .self_start()
}
