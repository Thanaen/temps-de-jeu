//! Logo de Temps de Jeu (#112, « Aiguille ») : le cadran de la zone de
//! notification sur une tuile sombre, anneau clair, aiguille et moyeu orange
//! vers deux heures. Une seule source donne l'icône de la fenêtre et les
//! fichiers d'icône livrés dans `assets/icons` (test `icones` de ce crate).
//!
//! Géométrie en unités de 256 (docs/design/design-system.md, section 4,
//! « Logo ») : des règles en points pour la taille optique, puis un calage
//! en pixels (trait et bord extérieur de l'anneau en pixels entiers).

use crate::raster::{capsule, coverage, disc, draw, over, ring, toward_two_o_clock};

/// `bg_surface` du thème sombre.
pub const TILE: [u8; 4] = [0x14, 0x17, 0x1A, 255];
/// `border_strong` du thème sombre, contour de la tuile à 48 points et plus.
pub const EDGE: [u8; 4] = [0x39, 0x41, 0x4A, 255];
/// `text_primary` du thème sombre.
pub const INK: [u8; 4] = [0xF3, 0xF5, 0xF6, 255];
/// `accent` du thème sombre.
pub const ACCENT: [u8; 4] = [0xFF, 0x7A, 0x1A, 255];

/// La tuile : pleine, jusqu'au bord (Windows, Linux), ou sur la grille des
/// icônes macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    Full,
    MacOs,
}

/// Une image du logo : affichée sur `points` de côté, rendue sur `pixels`
/// (le double sur un écran Retina).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Render {
    pub points: u32,
    pub pixels: u32,
    pub grid: Grid,
}

impl Render {
    /// Un pixel par point, sur la tuile pleine.
    pub const fn full(size: u32) -> Render {
        Render {
            points: size,
            pixels: size,
            grid: Grid::Full,
        }
    }

    /// Le logo en RVBA non prémultiplié, ligne par ligne.
    pub fn rgba(self) -> Vec<u8> {
        let shape = Shape::new(self);
        draw(self.pixels, |p| shape.paint(p))
    }
}

/// Les règles qui dépendent de la taille d'affichage, en points.
struct Optical {
    /// Jusqu'à cette taille comprise.
    up_to: u32,
    /// Agrandissement du cadran dans la tuile ; son trait s'épaissit avec
    /// lui, de 0,12 à 0,13 de la boîte.
    scale: f32,
    /// L'aiguille s'arrête à `reach` traits de l'anneau, pour ne pas s'y
    /// souder en petit.
    reach: f32,
    /// Contour `border_strong` dans la tuile.
    edge: bool,
}

#[rustfmt::skip]
const OPTICAL: [Optical; 10] = [
    Optical { up_to: 16, scale: 1.24, reach: 1.6, edge: false },
    Optical { up_to: 20, scale: 1.2, reach: 1.6, edge: false },
    Optical { up_to: 22, scale: 1.18, reach: 1.6, edge: false },
    Optical { up_to: 24, scale: 1.16, reach: 1.6, edge: false },
    Optical { up_to: 32, scale: 1.12, reach: 1.6, edge: false },
    Optical { up_to: 40, scale: 1.12, reach: 1.6, edge: false },
    Optical { up_to: 47, scale: 1.06, reach: 1.9, edge: false },
    Optical { up_to: 48, scale: 1.06, reach: 1.9, edge: true },
    Optical { up_to: 64, scale: 1., reach: 1.9, edge: true },
    Optical { up_to: u32::MAX, scale: 1., reach: 1.9, edge: true },
];

/// Unités de 256 : le cadran tient dans une boîte de 180, son anneau a un
/// rayon de 0,4 de la boîte, la tuile des coins de 58 et un contour de 4.
const BOX: f32 = 180.;
const RING: f32 = 0.4;
const TILE_RADIUS: f32 = 58.;
const EDGE_WIDTH: f32 = 4.;
/// Grille macOS : un corps de 206 (824 sur 1024), des coins de 46, et le
/// cadran réduit comme le corps par rapport à la tuile de 248 du dessin
/// approuvé.
const MAC_INSET: f32 = 25.;
const MAC_RADIUS: f32 = 46.;
const MAC_SHRINK: f32 = 206. / 248.;

/// Sur 16 pixels et moins, l'aiguille est plus fine que l'anneau et s'arrête
/// à un pixel de son bord intérieur : sinon elle n'est plus qu'un point.
const TINY: u32 = 16;
/// Pas de moyeu sur 20 pixels et moins : il empâterait le centre.
const NO_HUB: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Hand {
    /// Départ, compté depuis le centre : sur 16 pixels, le centre est un
    /// coin de pixel, et le bout arrondi y déborderait vers huit heures.
    start: f32,
    length: f32,
    width: f32,
    hub: Option<f32>,
}

/// Le dessin en pixels, calé.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    side: f32,
    tile_inset: f32,
    tile_radius: f32,
    /// Largeur du contour de la tuile, s'il y en a un.
    edge: Option<f32>,
    ring_radius: f32,
    stroke: f32,
    hand: Hand,
}

impl Shape {
    fn new(render: Render) -> Shape {
        let u = render.pixels as f32 / 256.;
        let optical = OPTICAL
            .iter()
            .find(|row| render.points <= row.up_to)
            .expect("la dernière ligne couvre toutes les tailles");
        let body = BOX * optical.scale;
        let width = (0.12 + 0.01 * (optical.scale - 1.) / 0.24) * body;
        let tiny = render.pixels <= TINY;
        // Le cadran rétrécit avec la tuile macOS, sauf sur 16 pixels où il
        // garderait trop peu de place pour l'aiguille.
        let (inset, tile_radius, shrink) = match render.grid {
            Grid::Full => (0., TILE_RADIUS, 1.),
            Grid::MacOs if tiny => (MAC_INSET, MAC_RADIUS, 1.),
            Grid::MacOs => (MAC_INSET, MAC_RADIUS, MAC_SHRINK),
        };
        let stroke = (width * shrink * u).round().max(1.);
        let outer = ((RING * body + width / 2.) * shrink * u).round();
        let ring_radius = outer - stroke / 2.;
        let hand = if tiny {
            let width = 1.5;
            Hand {
                start: 0.6,
                length: ring_radius - stroke / 2. - 1. - width / 2.,
                width,
                hub: None,
            }
        } else {
            Hand {
                start: 0.,
                length: ring_radius - optical.reach * stroke,
                width: stroke,
                hub: (render.pixels > NO_HUB).then_some(0.82 * stroke),
            }
        };
        Shape {
            side: render.pixels as f32,
            tile_inset: (inset * u).floor(),
            tile_radius: tile_radius * u,
            edge: optical.edge.then(|| (EDGE_WIDTH * u).round().max(1.)),
            ring_radius,
            stroke,
            hand,
        }
    }

    fn center(&self) -> (f32, f32) {
        (self.side / 2., self.side / 2.)
    }

    fn hand_ends(&self) -> ((f32, f32), (f32, f32)) {
        let c = self.center();
        (
            toward_two_o_clock(c, self.hand.start),
            toward_two_o_clock(c, self.hand.length),
        )
    }

    /// Distance signée au bord de la tuile (négative dedans).
    fn tile_distance(&self, p: (f32, f32)) -> f32 {
        let c = self.side / 2.;
        let half = c - self.tile_inset - self.tile_radius;
        let q = ((p.0 - c).abs() - half, (p.1 - c).abs() - half);
        let outside = (q.0.max(0.).powi(2) + q.1.max(0.).powi(2)).sqrt();
        outside + q.0.max(q.1).min(0.) - self.tile_radius
    }

    fn paint(&self, p: (f32, f32)) -> [f32; 4] {
        let c = self.center();
        let mut pixel = [0f32; 4];
        let tile = self.tile_distance(p);
        over(&mut pixel, TILE, coverage(tile));
        if let Some(edge) = self.edge {
            over(
                &mut pixel,
                EDGE,
                coverage((tile + edge / 2.).abs() - edge / 2.),
            );
        }
        over(&mut pixel, INK, ring(p, c, self.ring_radius, self.stroke));
        let (from, to) = self.hand_ends();
        let mut hand = capsule(p, from, to, self.hand.width);
        if let Some(hub) = self.hand.hub {
            hand = hand.max(disc(p, c, hub));
        }
        over(&mut pixel, ACCENT, hand);
        pixel
    }
}

/// Le logo en SVG, pour les tailles libres (icône `scalable` sous Linux) :
/// le dessin de 256 pixels.
pub fn svg() -> String {
    let s = Shape::new(Render::full(256));
    let (c, _) = s.center();
    let ((x1, y1), (x2, y2)) = s.hand_ends();
    let hex = |[r, g, b, _]: [u8; 4]| format!("#{r:02X}{g:02X}{b:02X}");
    let edge = s.edge.map_or(String::new(), |edge| {
        format!(
            r#"<rect x="{0}" y="{0}" width="{1}" height="{1}" rx="{2}" fill="none" stroke="{3}" stroke-width="{4}"/>"#,
            s.tile_inset + edge / 2.,
            s.side - 2. * s.tile_inset - edge,
            s.tile_radius - edge / 2.,
            hex(EDGE),
            edge,
        )
    });
    let hub = s.hand.hub.map_or(String::new(), |hub| {
        format!(
            r#"<circle cx="{c}" cy="{c}" r="{hub:.2}" fill="{}"/>"#,
            hex(ACCENT)
        )
    });
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">"#,
            r#"<rect x="{inset}" y="{inset}" width="{side}" height="{side}" rx="{rx}" fill="{tile}"/>{edge}"#,
            r#"<circle cx="{c}" cy="{c}" r="{ring}" fill="none" stroke="{ink}" stroke-width="{stroke}"/>"#,
            r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="{accent}" stroke-width="{hand}" stroke-linecap="round"/>{hub}"#,
            "</svg>\n",
        ),
        inset = s.tile_inset,
        side = s.side - 2. * s.tile_inset,
        rx = s.tile_radius,
        tile = hex(TILE),
        edge = edge,
        c = c,
        ring = s.ring_radius,
        ink = hex(INK),
        stroke = s.stroke,
        x1 = x1,
        y1 = y1,
        x2 = x2,
        y2 = y2,
        accent = hex(ACCENT),
        hand = s.hand.width,
        hub = hub,
    )
}

#[cfg(test)]
mod tests;
