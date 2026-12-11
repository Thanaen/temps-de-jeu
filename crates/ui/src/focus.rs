//! Anneau de focus (design-system.md, section 4). GPUI n'a ni `outline` ni
//! bordure extérieure : l'anneau s'écrit en deux ombres étalées.

use gpui::{BoxShadow, Rgba, point, px};

use crate::theme::{Colors, size};

/// Marge de 2 px de la couleur du fond sur lequel pose le contrôle, puis
/// anneau de 2 px de `focus_ring`. La marge reprend le fond réel : un
/// contrôle posé sur une surface ne doit pas la barrer d'un liseré `bg_app`.
pub fn focus_ring(colors: &Colors, background: Rgba) -> Vec<BoxShadow> {
    vec![
        shadow(colors.focus_ring, size::FOCUS_GAP + size::FOCUS_RING),
        shadow(background, size::FOCUS_GAP),
    ]
}

/// Anneau de 2 px collé au contrôle, sans marge : un segment dans son cadre.
pub fn tight_focus_ring(colors: &Colors) -> Vec<BoxShadow> {
    vec![shadow(colors.focus_ring, size::FOCUS_RING)]
}

/// Anneau de 2 px tracé à l'intérieur : une ligne de liste, que ses voisines
/// et le bord de la liste couvriraient.
pub fn inset_focus_ring(colors: &Colors) -> Vec<BoxShadow> {
    vec![BoxShadow {
        inset: true,
        ..shadow(colors.focus_ring, size::FOCUS_RING)
    }]
}

fn shadow(color: Rgba, spread: gpui::Pixels) -> BoxShadow {
    BoxShadow {
        color: color.into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: spread,
        inset: false,
    }
}
