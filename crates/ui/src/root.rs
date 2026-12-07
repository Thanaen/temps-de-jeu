//! Vue racine. Pour l'instant une page vide au thème Cadran ; les écrans
//! viendront avec les lots L13 et suivants (tasks.md).

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div};

use crate::theme::{Colors, font, type_size};

pub struct Root {
    colors: Colors,
}

impl Root {
    pub fn new() -> Self {
        Self {
            colors: Colors::dark(),
        }
    }
}

impl Default for Root {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(self.colors.bg_app)
            .font_family(font::TEXT)
            .text_size(type_size::BODY)
            .text_color(self.colors.text_tertiary)
            .child("Temps de Jeu")
    }
}
