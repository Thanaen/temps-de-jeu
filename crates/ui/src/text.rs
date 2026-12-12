//! Le texte courant de 13 px, partagé par le bandeau, les signaux et les
//! écrans : une phrase d'aide, une légende, un détail.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Rgba, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};

use crate::theme::{Colors, type_size};

pub fn small(text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(color)
        .child(text.into())
}

/// Un morceau de texte que `Role::Label` expose tel quel à un lecteur
/// d'écran : GPUI n'envoie pas à l'arbre d'accessibilité un texte simple.
pub fn exposed(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .child(text)
}

/// Une phrase qui tient lieu de liste : liste vide, recherche sans résultat.
/// Texte courant, interligne 1,5, 640 px au plus.
pub fn notice(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    color: Rgba,
) -> Stateful<Div> {
    exposed(id, text)
        .max_w(px(640.))
        .text_size(type_size::BODY)
        .line_height(relative(1.5))
        .text_color(color)
}

/// Étiquette d'une valeur (« Aujourd'hui »), lue avec elle.
pub fn label(id: impl Into<ElementId>, text: String, colors: &Colors) -> Stateful<Div> {
    let text = SharedString::from(text);
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .text_size(type_size::BODY)
        .font_weight(FontWeight::MEDIUM)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(colors.text_secondary)
        .child(text)
}

/// Le texte avec une majuscule initiale : « Samedi 28 novembre ».
pub fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
