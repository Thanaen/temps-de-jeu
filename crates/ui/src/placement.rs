//! Où poser le popover : près de l'icône de la zone de notification, sur
//! l'écran qui la porte.

use gpui::{Bounds, Pixels, Point, Size, point, px};

/// Écart entre le popover et l'icône, et entre le popover et le bord utile
/// de l'écran.
const GAP: Pixels = px(8.);

/// Où va le popover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Coin haut gauche de la fenêtre.
    pub origin: Point<Pixels>,
    /// Au-dessus de l'icône (barre des tâches en bas) : le popover grandit
    /// vers le haut.
    pub above: bool,
}

/// Un popover de taille `size` près de `anchor`, dans `visible` (la zone
/// utile de l'écran, sans barre des tâches ni barre des menus). Centré sous
/// ou sur l'icône : au-dessus quand elle est dans la moitié basse de l'écran
/// (barre des tâches en bas), dessous sinon. Il ne sort jamais de `visible`,
/// quitte à ne plus être centré.
pub fn place(anchor: Bounds<Pixels>, size: Size<Pixels>, visible: Bounds<Pixels>) -> Placement {
    let x = anchor.center().x - size.width / 2.;
    let above = anchor.center().y > visible.center().y;
    let y = if above {
        anchor.top() - GAP - size.height
    } else {
        anchor.bottom() + GAP
    };
    Placement {
        origin: point(
            clamp(x, visible.left() + GAP, visible.right() - GAP - size.width),
            clamp(y, visible.top() + GAP, visible.bottom() - GAP - size.height),
        ),
        above,
    }
}

/// Un rectangle de l'agent en pixels de GPUI.
pub fn bounds(rect: tdj_platform::popover::Rect) -> Bounds<Pixels> {
    // Des coordonnées d'écran : un f32 les tient.
    let px = |v: f64| px(v as f32);
    Bounds {
        origin: point(px(rect.x), px(rect.y)),
        size: gpui::size(px(rect.width), px(rect.height)),
    }
}

/// Sans icône connue, le coin où vit la zone de notification : en haut à
/// droite sous macOS (barre des menus), en bas à droite ailleurs.
pub fn corner(visible: Bounds<Pixels>) -> Bounds<Pixels> {
    let y = if cfg!(target_os = "macos") {
        visible.top()
    } else {
        visible.bottom()
    };
    Bounds {
        origin: point(visible.right(), y),
        size: Size::default(),
    }
}

/// `value` ramené entre `low` et `high` ; `low` l'emporte quand l'écran est
/// plus petit que le popover.
fn clamp(value: Pixels, low: Pixels, high: Pixels) -> Pixels {
    value.min(high).max(low)
}

#[cfg(test)]
mod tests;
