//! Contenu provisoire d'un onglet : le titre de l'écran, dans sa zone qui
//! défile. Chaque lot suivant remplace le sien par son écran, qui garde de
//! la même façon son [`ScrollArea`].

use gpui::{App, Div, FontWeight, ParentElement as _, SharedString, Styled as _, div, relative};

use crate::appearance::Appearance;
use crate::i18n::I18n;
use crate::i18n::Text;
use crate::scroll::ScrollArea;
use crate::theme::{size, space, type_size};

pub struct Placeholder {
    title: Text,
    scroll: ScrollArea,
}

impl Placeholder {
    /// `id` distingue la barre de défilement de cet écran de celles des autres.
    pub fn new(id: usize, title: Text) -> Placeholder {
        Placeholder {
            title,
            scroll: ScrollArea::new(("screen", id)),
        }
    }

    /// Chaque onglet s'ouvre en haut.
    pub fn scroll_to_top(&self) {
        self.scroll.scroll_to_top();
    }

    #[cfg(test)]
    pub fn scroll_to(&self, y: gpui::Pixels) {
        self.scroll.scroll_to(y);
    }

    #[cfg(test)]
    pub fn scroll_y(&self) -> gpui::Pixels {
        self.scroll.offset_y()
    }

    pub fn render(&self, cx: &App) -> Div {
        let colors = Appearance::colors(cx);
        let title = SharedString::from(cx.global::<I18n>().text(self.title));
        self.scroll.render(
            &colors,
            div()
                .max_w(size::CONTENT_MAX_WIDTH)
                .mx_auto()
                .px(size::PAGE_MARGIN)
                .pt(space::S6)
                .pb(size::PAGE_MARGIN)
                .child(
                    div()
                        .text_size(type_size::TITLE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(relative(1.2))
                        .text_color(colors.text_primary)
                        .child(title),
                ),
        )
    }
}
