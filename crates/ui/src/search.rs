//! Champ de recherche (design-system.md, section 4, « Champ de recherche ») :
//! loupe, saisie, puis la croix « Vider la recherche » tant que le champ
//! contient du texte. La saisie, le curseur et la sélection viennent de
//! gpui-base (research.md R1) ; le cadre, les couleurs et la croix sont ceux
//! des maquettes.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Div, Entity, Focusable as _, InteractiveElement as _, MouseButton,
    ParentElement as _, Pixels, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};
use gpui_base::input::{InputAccessibility, InputEditorStyle, InputState};

use crate::focus::focus_ring;
use crate::icon::Icon;
use crate::theme::{Colors, radius, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// L'état d'un champ de recherche : Échap le vide.
pub fn search_state(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).clean_on_escape())
}

/// Vide le champ et y laisse le focus : la croix et « Afficher tous les
/// jeux ».
pub fn clear_search(state: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.clean(window, cx);
        state.focus(window, cx);
    });
}

/// Le champ, de largeur `width`, posé sur `bg_app`. `label` sert de texte
/// indicatif et de nom accessible ; `clear` nomme la croix.
pub fn search_field(
    id: &'static str,
    state: &Entity<InputState>,
    width: Pixels,
    label: String,
    clear: String,
    colors: &Colors,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let label = SharedString::from(label);
    state.update(cx, |state, cx| {
        if *state.presentation().placeholder() != label {
            state.set_placeholder(label.clone(), window, cx);
        }
        state.set_editor_style(InputEditorStyle {
            foreground: colors.text_primary.into(),
            muted_foreground: colors.text_tertiary.into(),
            background: colors.bg_surface.into(),
            border: colors.border_strong.into(),
            selection: colors.data_bar.into(),
            caret: colors.text_primary.into(),
            ..InputEditorStyle::default()
        });
        state.set_accessibility(
            InputAccessibility::new(Some(Role::SearchInput))
                .with_label(Some(label.clone()))
                .with_placeholder(Some(label)),
        );
    });
    let empty = state.read(cx).text().len() == 0;
    let focused = state.focus_handle(cx).is_focused(window);
    let ring = focus_ring(colors, colors.bg_app);
    div()
        .id(id)
        .flex_none()
        .w(width)
        .h(size::CONTROL_HEIGHT)
        .flex()
        .items_center()
        .gap(space::S2)
        .pl(px(10.))
        .rounded(radius::MD)
        .border_1()
        .border_color(colors.border_strong)
        .bg(colors.bg_surface)
        .hover(|style| style.bg(colors.bg_hover))
        .when(focused, |field| field.shadow(ring))
        .text_size(type_size::SMALL)
        .line_height(px(16.))
        .text_color(colors.text_primary)
        .cursor_text()
        // Un clic dans le cadre, hors du texte, place aussi le focus dans le
        // champ.
        .on_mouse_down(MouseButton::Left, {
            let state = state.clone();
            move |_, window, cx| {
                if !window.default_prevented() {
                    state.update(cx, |state, cx| state.focus(window, cx));
                    window.prevent_default();
                }
            }
        })
        .child(Icon::Search.element(px(16.), colors.text_tertiary))
        .child(div().flex_1().min_w_0().child(state.clone()))
        .map(|field| {
            if empty {
                field.child(div().flex_none().w(space::S2))
            } else {
                field.child(clear_button(id, state, clear, colors))
            }
        })
}

/// La croix : cible de 32 px, hors de l'ordre de tabulation (Échap fait la
/// même chose).
fn clear_button(
    id: &'static str,
    state: &Entity<InputState>,
    clear: String,
    colors: &Colors,
) -> Stateful<Div> {
    let clear = SharedString::from(clear);
    let group = SharedString::from(format!("{id}-clear"));
    let hover = colors.text_primary;
    let button = div()
        .id(group.clone())
        .group(group.clone())
        .role(Role::Button)
        .aria_label(clear.clone())
        .flex_none()
        .size(size::CONTROL_HEIGHT)
        // Sur le contour du champ : la cible fait 32 px sans grandir le champ.
        .m(px(-1.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::MD)
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_hover))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click({
            let state = state.clone();
            move |_, window, cx| clear_search(&state, window, cx)
        })
        .child(
            Icon::Close
                .element(px(16.), colors.text_secondary)
                .group_hover(group, move |style| style.text_color(hover)),
        );
    with_tooltip(button, Anchor::end(), move |_, _| Some(clear.clone()))
}
