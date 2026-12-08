//! Zone qui défile d'un écran, avec sa barre.
//!
//! GPUI fait défiler mais ne dessine pas de barre : on prend celle de
//! `gpui-component` (research.md R1) et on lui donne le dessin du design
//! system (section 4, « Défilement ») : pouce de 8 px arrondi, `data_bar`,
//! `text_secondary` au survol et pendant qu'on le tire, zone cliquable de
//! 16 px au bord droit, toujours visible, sans animation.
//!
//! Chaque écran garde son [`ScrollArea`] dans un champ et l'appelle autour de
//! ce qui défile : la coquille ne défile pas, ce qui laisse à un écran un
//! en-tête fixe au-dessus de ses lignes (DESIGN.md, règle 31).

use gpui::{
    Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Rgba, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, div, point, px,
};
use gpui_component::scroll::{Scrollbar, ScrollbarMode, ScrollbarThumbStyle, ScrollbarTrackStyle};

use crate::theme::{Colors, size};

/// Hauteur minimale du pouce : il reste attrapable avec un très long contenu.
const MIN_THUMB: gpui::Pixels = px(32.);

/// Piste invisible, sans bordure, dans tous les états.
fn track_style(track: ScrollbarTrackStyle) -> ScrollbarTrackStyle {
    track
        .width(size::SCROLLBAR_HIT)
        .bg(gpui::transparent_black())
        .border_color(gpui::transparent_black())
}

#[derive(Clone)]
pub struct ScrollArea {
    id: ElementId,
    handle: ScrollHandle,
}

impl ScrollArea {
    /// `id` distingue la barre de cette zone de celles des autres écrans.
    pub fn new(id: impl Into<ElementId>) -> ScrollArea {
        ScrollArea {
            id: id.into(),
            handle: ScrollHandle::new(),
        }
    }

    pub fn scroll_to_top(&self) {
        self.handle.set_offset(point(px(0.), px(0.)));
    }

    #[cfg(test)]
    pub fn scroll_to(&self, y: gpui::Pixels) {
        self.handle.set_offset(point(px(0.), y));
    }

    #[cfg(test)]
    pub fn offset_y(&self) -> gpui::Pixels {
        self.handle.offset().y
    }

    /// La zone prend la place qu'on lui laisse (`flex_1`) ; `content` prend
    /// sa largeur.
    pub fn render(&self, colors: &Colors, content: impl IntoElement) -> Div {
        let (normal, active) = (colors.data_bar, colors.text_secondary);
        let thumb = move |style: ScrollbarThumbStyle, color: Rgba| {
            style
                .bg(color)
                .width(size::SCROLLBAR_THUMB)
                .inset((size::SCROLLBAR_HIT - size::SCROLLBAR_THUMB) / 2.)
                .radius(size::SCROLLBAR_THUMB / 2.)
                .min_length(MIN_THUMB)
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .id(self.id.clone())
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.handle)
                    .child(content),
            )
            .child(
                div().absolute().inset_0().child(
                    Scrollbar::vertical(&self.handle)
                        .id((self.id.clone(), "bar"))
                        .mode(ScrollbarMode::Always)
                        .styles(|styles| {
                            styles
                                // Piste posée explicitement : le dessin ne doit
                                // pas dépendre du thème de gpui-component.
                                .track(track_style)
                                .track_hover(track_style)
                                .track_active(track_style)
                                .thumb(|style| thumb(style, normal))
                                .thumb_hover(|style| thumb(style, active))
                                .thumb_active(|style| thumb(style, active))
                        }),
                ),
            )
    }
}

#[cfg(test)]
mod tests;
