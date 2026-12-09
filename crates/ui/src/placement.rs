//! Où poser le popover : près de l'icône de la zone de notification, sur
//! l'écran qui la porte.

use gpui::{Bounds, Pixels, Point, Size, point, px};

/// Écart entre le popover et l'icône, et entre le popover et le bord utile
/// de l'écran.
const GAP: Pixels = px(8.);

/// L'icône telle que l'agent la passe en argument : `x,y,largeur,hauteur`,
/// en pixels logiques de l'écran. `None` si le texte ne se lit pas.
pub fn parse_anchor(text: &str) -> Option<Bounds<Pixels>> {
    let mut numbers = text.split(',').map(|n| n.trim().parse::<f32>().ok());
    let mut next = || numbers.next().flatten().filter(|n| n.is_finite());
    let (x, y, width, height) = (next()?, next()?, next()?, next()?);
    if numbers.next().is_some() || width < 0. || height < 0. {
        return None;
    }
    Some(Bounds {
        origin: point(px(x), px(y)),
        size: gpui::size(px(width), px(height)),
    })
}

/// Coin haut gauche d'un popover de taille `size` près de `anchor`, dans
/// `visible` (la zone utile de l'écran, sans barre des tâches ni barre des
/// menus). Centré sous ou sur l'icône : au-dessus quand elle est dans la
/// moitié basse de l'écran (barre des tâches en bas), dessous sinon. Il ne
/// sort jamais de `visible`, quitte à ne plus être centré.
pub fn place(anchor: Bounds<Pixels>, size: Size<Pixels>, visible: Bounds<Pixels>) -> Point<Pixels> {
    let x = anchor.center().x - size.width / 2.;
    let y = if anchor.center().y > visible.center().y {
        anchor.top() - GAP - size.height
    } else {
        anchor.bottom() + GAP
    };
    point(
        clamp(x, visible.left() + GAP, visible.right() - GAP - size.width),
        clamp(y, visible.top() + GAP, visible.bottom() - GAP - size.height),
    )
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
