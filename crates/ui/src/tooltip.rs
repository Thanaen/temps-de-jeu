//! Infobulle d'un contrôle sans libellé visible (l'icône Réglages).
//!
//! Dessinée par l'app plutôt que prise à `gpui-component` : celle-ci veut un
//! `Root` autour de la fenêtre, le thème de cette bibliothèque et deux
//! glissements animés (150 et 200 ms) hors des animations retenues par le
//! design system.

use gpui::{
    AnyView, App, AppContext as _, BoxShadow, Context, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, black, div, point, px,
};

use crate::appearance::Appearance;
use crate::theme::{font, radius, space, type_size};

pub struct Tooltip {
    text: SharedString,
}

/// Constructeur à passer à `.tooltip(...)`.
pub fn tooltip(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tooltip { text }).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Appearance::colors(cx);
        div()
            .px(space::S2)
            .py(space::S1)
            .rounded(radius::MD)
            .border_1()
            .border_color(colors.border_strong)
            .bg(colors.bg_raised)
            .text_color(colors.text_primary)
            .font_family(font::TEXT)
            .text_size(type_size::SMALL)
            .shadow(vec![BoxShadow {
                color: black().opacity(0.4),
                offset: point(px(0.), px(4.)),
                blur_radius: px(12.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(self.text.clone())
    }
}
