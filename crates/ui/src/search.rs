//! Champ de recherche (design-system.md, section 4, « Champ de recherche ») :
//! loupe, saisie, puis la croix « Vider la recherche » tant que le champ
//! contient du texte. La saisie, le curseur et la sélection viennent de
//! gpui-base (research.md R1) ; le cadre, les couleurs et la croix sont ceux
//! des maquettes. Le même champ sert à « Fusionner avec… ».

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, InteractiveElement as _,
    MouseButton, ParentElement as _, Rgba, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
/// Les gestes du champ qu'un écran peut prendre avant lui, pour le relier à
/// sa liste (`capture_action` sur [`SearchField::element`]).
pub use gpui_base::input::{Enter, Escape, MoveDown, MoveUp};
use gpui_base::input::{InputAccessibility, InputEditorStyle, InputEvent, InputState};
use tdj_core::format::search_key;
use tdj_store::LibraryGame;

use crate::focus::focus_ring;
use crate::i18n::{I18n, Text};
use crate::icon::Icon;
use crate::theme::{Colors, radius, size, space, type_size};
use crate::tooltip::{Anchor, with_tooltip};

/// Hauteur de ligne de la saisie. gpui-base dessine un curseur de 0,85 fois
/// cette hauteur, centré dans la ligne, et GPUI arrondit chacun de ses bords
/// au pixel : 18 px donnent les 16 px des maquettes (mesuré).
const LINE_HEIGHT: gpui::Pixels = px(18.);
/// Écart entre le contour du champ et la loupe.
pub const ICON_INSET: gpui::Pixels = px(10.);

/// Longueur de la saisie redite dans « Aucun jeu ne correspond à … ».
const QUERY_ECHO_CHARS: usize = 24;

/// La saisie redite dans « Aucun jeu ne correspond à … » : coupée à
/// [`QUERY_ECHO_CHARS`] caractères, sans espace avant les points de
/// suspension.
pub fn echo(typed: &str) -> String {
    match typed.char_indices().nth(QUERY_ECHO_CHARS) {
        Some((cut, _)) => format!("{}…", typed[..cut].trim_end()),
        None => typed.to_owned(),
    }
}

/// Le jeu répond à la recherche par son nom ou par celui d'un jeu qu'il a
/// absorbé, sans tenir compte des majuscules, des accents ni des ligatures.
pub fn matches(game: &LibraryGame, query: &str) -> bool {
    query.is_empty()
        || std::iter::once(&game.name)
            .chain(game.absorbed.iter().map(|absorbed| &absorbed.name))
            .any(|name| search_key(name).contains(query))
}

#[derive(Clone)]
pub struct SearchField {
    state: Entity<InputState>,
}

impl SearchField {
    /// Un champ qu'Échap vide. `on_change` reçoit la saisie telle que la
    /// compare [`search_key`] : sans espaces autour, en minuscules, sans
    /// accents ni ligatures.
    pub fn new<T: 'static>(
        window: &mut Window,
        cx: &mut Context<T>,
        on_change: impl Fn(&mut T, String, &mut Context<T>) + 'static,
    ) -> SearchField {
        let state = cx.new(|cx| InputState::new(window, cx).clean_on_escape());
        cx.subscribe(&state, move |owner, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let query = search_key(state.read(cx).value().trim());
                on_change(owner, query, cx);
            }
        })
        .detach();
        SearchField { state }
    }

    /// La saisie, sans espaces autour.
    pub fn typed(&self, cx: &App) -> String {
        self.state.read(cx).value().trim().to_owned()
    }

    pub fn is_empty(&self, cx: &App) -> bool {
        self.state.read(cx).text().len() == 0
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.state.focus_handle(cx).is_focused(window)
    }

    /// Le focus dans le champ, son texte sélectionné (Ctrl+F ou Cmd+F).
    pub fn focus_and_select(&self, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
    }

    /// Vide le champ ; `on_change` le saura.
    pub fn clear(&self, window: &mut Window, cx: &mut App) {
        if !self.is_empty(cx) {
            self.state.update(cx, |state, cx| state.clean(window, cx));
        }
    }

    /// Vide le champ et y laisse le focus : la croix et « Afficher tous les
    /// jeux ».
    pub fn clear_and_focus(&self, window: &mut Window, cx: &mut App) {
        self.clear(window, cx);
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    /// Le champ, posé sur `background` (la marge de l'anneau de focus) ; la
    /// largeur est à l'appelant. `label` sert de texte indicatif et de nom
    /// accessible.
    pub fn element(
        &self,
        id: &'static str,
        label: String,
        background: Rgba,
        colors: &Colors,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let label = SharedString::from(label);
        // Le thème et la langue peuvent changer : le style suit à chaque
        // dessin (ces deux réglages ne redessinent rien).
        self.state.update(cx, |state, cx| {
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
        let clear = (!self.is_empty(cx))
            .then(|| self.clear_button(id, cx.global::<I18n>().text(Text::SearchClear), colors));
        let ring = focus_ring(colors, background);
        let state = self.state.clone();
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .flex_none()
            .h(size::CONTROL_HEIGHT)
            .flex()
            .items_center()
            .gap(space::S2)
            .pl(ICON_INSET)
            .rounded(radius::MD)
            .border_1()
            .border_color(colors.border_strong)
            .bg(colors.bg_surface)
            .hover(|style| style.bg(colors.bg_hover))
            .when(self.is_focused(window, cx), |field| field.shadow(ring))
            .text_size(type_size::SMALL)
            .line_height(LINE_HEIGHT)
            .text_color(colors.text_primary)
            .cursor_text()
            // Un clic dans le cadre, hors du texte, place aussi le focus dans
            // le champ.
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
            .child(div().flex_1().min_w_0().child(state))
            .map(|field| match clear {
                Some(clear) => field.child(clear),
                None => field.child(div().flex_none().w(space::S2)),
            })
    }

    /// La croix : cible de 32 px, hors de l'ordre de tabulation (Échap fait
    /// la même chose).
    fn clear_button(&self, id: &'static str, label: String, colors: &Colors) -> Stateful<Div> {
        let label = SharedString::from(label);
        let group = SharedString::from(format!("{id}-clear"));
        let hover = colors.text_primary;
        let field = self.clone();
        let button = div()
            .id(group.clone())
            .group(group.clone())
            .role(Role::Button)
            .aria_label(label.clone())
            .flex_none()
            .size(size::CONTROL_HEIGHT)
            // Sur le contour du champ, à droite : la cible fait 32 px sans
            // grandir le champ.
            .mt(px(-1.))
            .mr(px(-1.))
            .mb(px(-1.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::MD)
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(move |_, window, cx| field.clear_and_focus(window, cx))
            .child(
                Icon::Close
                    .element(px(16.), colors.text_secondary)
                    .group_hover(group, move |style| style.text_color(hover)),
            );
        with_tooltip(button, Anchor::end(), move |_, _| Some(label.clone()))
    }

    #[cfg(test)]
    pub(crate) fn value_for_test(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }
}
