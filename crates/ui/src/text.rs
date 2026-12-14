//! Le texte courant de 13 px, partagé par le bandeau, les signaux et les
//! écrans : une phrase d'aide, une légende, un détail.

use gpui::{
    Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, Rgba, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div, px, relative,
};

use gpui::prelude::FluentBuilder as _;
use tdj_core::stats::Gap;

use crate::i18n::I18n;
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

/// Le titre d'un écran : 22 px, demi-gras, lu comme un titre.
pub fn page_title(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    colors: &Colors,
) -> Stateful<Div> {
    exposed(id, text)
        .role(Role::Heading)
        .text_size(type_size::TITLE)
        .font_weight(FontWeight::SEMIBOLD)
        .line_height(relative(1.2))
        .text_color(colors.text_primary)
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

/// « Steam · suivi depuis le 12 oct. 2026 · dernière session aujourd'hui » :
/// le même écart autour de chaque point. Un lecteur d'écran lit les parties
/// séparées par des virgules.
pub fn dots(id: impl Into<ElementId>, parts: Vec<String>, colors: &Colors) -> Stateful<Div> {
    let spoken = parts.join(", ");
    let mut line = div()
        .id(id)
        .role(Role::Label)
        .aria_label(SharedString::from(spoken))
        .flex()
        .flex_wrap()
        .items_baseline()
        .text_size(type_size::SMALL)
        .line_height(relative(type_size::LINE_HEIGHT_TEXT))
        .text_color(colors.text_secondary);
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            line = line.child(div().mx(px(6.)).child("·"));
        }
        line = line.child(div().child(SharedString::from(part)));
    }
    line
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

/// L'écart d'une période avec celle d'avant, en mots, sous son total : la
/// ligne est réservée, écrite ou non (DESIGN.md, règle 1). Un lecteur
/// d'écran lit la durée en toutes lettres.
pub fn gap_line(id: &'static str, gap: Option<Gap>, i18n: &I18n, colors: &Colors) -> Div {
    div().min_h(px(18.)).when_some(gap, |line, gap| {
        line.child(
            exposed(id, i18n.compare(gap, false))
                .debug_selector(move || id.into())
                .aria_label(SharedString::from(i18n.compare(gap, true)))
                .text_size(type_size::SMALL)
                .line_height(relative(type_size::LINE_HEIGHT_TEXT))
                .text_color(colors.text_secondary),
        )
    })
}
