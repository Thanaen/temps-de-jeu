//! « Renommer » sur place (design-system.md, « Renommer sur place ») : le
//! nom de la fiche devient un champ, son texte entier sélectionné. Entrée
//! valide, Échap annule ; le focus parti ailleurs valide aussi, pour ne pas
//! perdre ce qui a été tapé. Un nom vide garde l'ancien, sans message.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, ParentElement as _, Role, SharedString, Styled as _, Window, div, px,
};
use gpui_base::input::{InputAccessibility, InputEditorStyle, InputEvent, InputState};

use super::correct::RenameEnd;
use super::{GameSheet, NAME_LINE};
use crate::focus::focus_ring;
use crate::search::Escape;
use crate::theme::{Colors, radius, space, type_size};

/// Hauteur du champ (maquettes).
const HEIGHT: gpui::Pixels = px(36.);
/// Hauteur de ligne de la saisie, au corps `title` : gpui-base dessine un
/// curseur de 0,85 fois cette hauteur (search.rs).
const LINE_HEIGHT: gpui::Pixels = px(24.);
/// Le libellé « Nom du jeu », au-dessus du champ, hors du flux.
const LABEL_LINE: gpui::Pixels = px(16.);
/// Le champ ne s'étire pas au-delà : un nom plus long y défile.
const MAX_WIDTH: gpui::Pixels = px(420.);

pub(super) struct Rename {
    state: Entity<InputState>,
}

impl Rename {
    pub(super) fn new(name: &str, window: &mut Window, cx: &mut Context<GameSheet>) -> Rename {
        let value = SharedString::from(name.to_owned());
        let state = cx.new(|cx| InputState::new(window, cx).default_value(value));
        cx.subscribe_in(
            &state,
            window,
            |sheet, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => sheet.commit_rename(RenameEnd::Enter, window, cx),
                InputEvent::Blur => sheet.commit_rename(RenameEnd::Blur, window, cx),
                InputEvent::Change | InputEvent::Focus => {}
            },
        )
        .detach();
        state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        Rename { state }
    }

    /// La saisie, sans les espaces qui l'entourent (contracts/ipc.md).
    pub(super) fn typed(&self, cx: &App) -> String {
        self.state.read(cx).value().trim().to_owned()
    }

    #[cfg(test)]
    pub(super) fn state(&self) -> &Entity<InputState> {
        &self.state
    }

    /// Le champ, à la place exacte de la ligne du nom : ses 36 px en
    /// débordent de 2 px au-dessus et de 3 px en dessous, des pixels
    /// entiers, et le libellé « Nom du jeu » se pose 4 px au-dessus, hors du
    /// flux. Rien en dessous ne bouge, pas même d'un pixel d'arrondi
    /// (DESIGN.md, règle 1).
    pub(super) fn element(
        &self,
        label: String,
        colors: &Colors,
        window: &mut Window,
        cx: &mut Context<GameSheet>,
    ) -> Div {
        let label = SharedString::from(label);
        self.state.update(cx, |state, _| {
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
                InputAccessibility::new(Some(Role::TextInput)).with_label(Some(label.clone())),
            );
        });
        let focused = self.state.focus_handle(cx).is_focused(window);
        let ring = focus_ring(colors, colors.bg_app);
        let above = px(2.);
        div()
            .debug_selector(|| "game-rename-slot".to_owned())
            .relative()
            .w_full()
            .max_w(MAX_WIDTH)
            .mt(-above)
            .mb(-(HEIGHT - NAME_LINE - above))
            .child(
                div()
                    .debug_selector(|| "game-rename-label".to_owned())
                    .absolute()
                    .left_0()
                    .top(-(LABEL_LINE + space::S1))
                    .text_size(type_size::CAPTION)
                    .line_height(LABEL_LINE)
                    .whitespace_nowrap()
                    .text_color(colors.text_secondary)
                    .child(label),
            )
            .child(
                div()
                    .id("game-rename-field")
                    .debug_selector(|| "game-rename-field".to_owned())
                    .h(HEIGHT)
                    .px(space::S3)
                    .flex()
                    .items_center()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(colors.border_strong)
                    .bg(colors.bg_surface)
                    .when(focused, |field| field.shadow(ring))
                    .text_size(type_size::TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(LINE_HEIGHT)
                    .text_color(colors.text_primary)
                    .cursor_text()
                    // Avant le champ, qui garderait Échap pour lui.
                    .capture_action(cx.listener(|sheet, _: &Escape, window, cx| {
                        sheet.cancel_rename(window, cx);
                        cx.stop_propagation();
                    }))
                    .child(div().flex_1().min_w_0().child(self.state.clone())),
            )
    }
}
