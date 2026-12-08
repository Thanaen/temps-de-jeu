//! Visuel d'un jeu sans jaquette : ses initiales, dans un pavé 2:3. Les
//! jaquettes téléchargées arrivent avec le lot qui les récupère ; d'ici là,
//! tous les jeux ont ce visuel.

use gpui::{Div, FontWeight, ParentElement as _, SharedString, Styled as _, div, px};

use crate::icon::Icon;
use crate::theme::{Colors, font, radius};

/// Les initiales des deux premiers mots : « Rouille & Braise » donne « RB ».
fn initials(name: &str) -> String {
    name.split(|c: char| c.is_whitespace() || matches!(c, '.' | '-' | '_' | ':'))
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .take(2)
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .flat_map(char::to_uppercase)
        .collect()
}

/// Pavé de `width` px de large et `1,5 × width` de haut. Décoratif : le nom du
/// jeu à côté suffit à un lecteur d'écran.
pub fn monogram(name: &str, width: f32, colors: &Colors) -> Div {
    let initials = initials(name);
    let tile = div()
        .flex_none()
        .w(px(width))
        .h(px((width * 1.5).round()))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::COVER)
        .border_1()
        .border_color(colors.border_subtle)
        .bg(colors.bg_raised)
        .text_color(colors.text_secondary);
    if initials.is_empty() {
        tile.child(
            Icon::Gamepad.element(px((width * 0.45).round().max(12.)), colors.text_secondary),
        )
    } else {
        tile.font_family(font::TEXT)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px((width * 0.34).round().max(11.)))
            .child(SharedString::from(initials))
    }
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_come_from_the_first_two_words() {
        assert_eq!(initials("Astérie"), "A");
        assert_eq!(initials("Rouille & Braise"), "RB");
        assert_eq!(initials("Le Dernier Phare"), "LD");
        assert_eq!(initials("hades_ii.exe"), "HI");
        assert_eq!(initials("éclat"), "É");
        assert_eq!(initials("…"), "");
    }
}
