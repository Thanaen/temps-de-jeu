//! Logo de Temps de Jeu (#112, « Aiguille ») : le cadran de la zone de
//! notification sur une tuile sombre, anneau clair, aiguille et moyeu orange
//! vers deux heures. Une seule source donne l'icône de la fenêtre et les
//! fichiers d'icône livrés (`assets/icons`, `cargo run -p tdj-agent
//! --example icones`).
//!
//! Géométrie en unités de 256 (docs/design/design-system.md, section 4,
//! « Logo »), puis calée sur la grille des pixels : trait et bord extérieur
//! de l'anneau en pixels entiers, tuile jusqu'au bord.

use crate::raster::{coverage, draw, over, segment_distance};

/// `bg_surface` du thème sombre.
pub const TILE: [u8; 4] = [0x14, 0x17, 0x1A, 255];
/// `border_strong` du thème sombre, contour de la tuile à 48 points et plus.
pub const EDGE: [u8; 4] = [0x39, 0x41, 0x4A, 255];
/// `text_primary` du thème sombre.
pub const INK: [u8; 4] = [0xF3, 0xF5, 0xF6, 255];
/// `accent` du thème sombre.
pub const ACCENT: [u8; 4] = [0xFF, 0x7A, 0x1A, 255];

/// La tuile : pleine (Windows, Linux) ou sur la grille des icônes macOS
/// (corps de 824 sur 1024, le reste transparent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    Full,
    MacOs,
}

/// Taille optique : en petit, le cadran grossit dans la tuile et son trait
/// s'épaissit, pour rester lisible.
const OPTICAL: [(u32, f32); 8] = [
    (16, 1.24),
    (20, 1.2),
    (22, 1.18),
    (24, 1.16),
    (32, 1.12),
    (40, 1.12),
    (48, 1.06),
    (64, 1.),
];

/// Le dessin en pixels, calé.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    size: f32,
    tile_inset: f32,
    tile_radius: f32,
    /// Largeur du contour de la tuile, s'il y en a un.
    edge: Option<f32>,
    ring_radius: f32,
    stroke: f32,
    hand_width: f32,
    hand_length: f32,
    /// Départ de l'aiguille, compté depuis le centre : sur 16 pixels, le
    /// centre est un coin de pixel, et le bout arrondi y déborderait vers
    /// huit heures.
    hand_start: f32,
    hub: Option<f32>,
}

impl Shape {
    /// Pour un affichage de `points` de côté, rendu sur `pixels` de côté
    /// (le double sur un écran Retina).
    fn new(points: u32, pixels: u32, grid: Grid) -> Shape {
        let u = pixels as f32 / 256.;
        let scale = OPTICAL
            .iter()
            .find(|(up_to, _)| points <= *up_to)
            .map_or(1., |(_, scale)| *scale);
        let body = 180. * scale;
        let width = (0.12 + 0.01 * (scale - 1.) / 0.24) * body;
        let radius = 0.4 * body;
        // La tuile pleine va jusqu'au bord, à toutes les tailles. Sur la
        // grille macOS, le cadran rétrécit avec la tuile, sauf à 16 pixels où
        // il garderait trop peu de place pour l'aiguille.
        let (inset, tile_radius, shrink) = match grid {
            Grid::Full => (0., 58., 1.),
            Grid::MacOs if pixels <= 16 => (25., 46., 1.),
            Grid::MacOs => (25., 46., 206. / 248.),
        };
        let stroke = (width * shrink * u).round().max(1.);
        let outer = ((radius + width / 2.) * shrink * u).round();
        let ring_radius = outer - stroke / 2.;
        // L'aiguille s'arrête à plus d'un trait de l'anneau, pour ne pas s'y
        // souder en petit. Sur 16 pixels, plus fine que l'anneau, elle
        // s'arrête à un pixel de son bord intérieur : sinon elle n'est plus
        // qu'un point. Moyeu et finesse dépendent des pixels, pas des points :
        // le 16 points Retina a le dessin du 32.
        let reach = if points <= 40 { 1.6 } else { 1.9 };
        let thin = pixels <= 16;
        let (hand_width, hand_length) = if thin {
            let inner = ring_radius - stroke / 2.;
            (1.5, inner - 1. - 0.75)
        } else {
            (stroke, ring_radius - reach * stroke)
        };
        Shape {
            size: pixels as f32,
            tile_inset: (inset * u).floor(),
            tile_radius: tile_radius * u,
            edge: (points >= 48).then(|| (4. * u).round().max(1.)),
            ring_radius,
            stroke,
            hand_width,
            hand_length,
            hand_start: if thin { 0.6 } else { 0. },
            // Pas de moyeu sur 20 pixels et moins : il empâterait le centre.
            hub: (pixels > 20).then_some(0.82 * stroke),
        }
    }

    fn center(&self) -> f32 {
        self.size / 2.
    }

    /// Point de l'aiguille, vers deux heures, à `distance` du centre.
    fn along(&self, distance: f32) -> (f32, f32) {
        let angle = std::f32::consts::FRAC_PI_6;
        let c = self.center();
        (c + distance * angle.cos(), c - distance * angle.sin())
    }

    /// Distance signée au bord de la tuile (négative dedans).
    fn tile_distance(&self, p: (f32, f32)) -> f32 {
        let c = self.center();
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
        let from_center = ((p.0 - c).powi(2) + (p.1 - c).powi(2)).sqrt();
        over(
            &mut pixel,
            INK,
            coverage((from_center - self.ring_radius).abs() - self.stroke / 2.),
        );
        let hand = (self.along(self.hand_start), self.along(self.hand_length));
        let mut hand = coverage(segment_distance(p, hand.0, hand.1) - self.hand_width / 2.);
        if let Some(hub) = self.hub {
            hand = hand.max(coverage(from_center - hub));
        }
        over(&mut pixel, ACCENT, hand);
        pixel
    }
}

/// Le logo, en RVBA non prémultiplié, pour un affichage de `points` de côté
/// rendu sur `pixels` de côté.
pub fn pixels(points: u32, pixels: u32, grid: Grid) -> Vec<u8> {
    let shape = Shape::new(points, pixels, grid);
    draw(pixels, |p| shape.paint(p))
}

/// Le logo en SVG, pour les tailles libres (icône `scalable` sous Linux).
pub fn svg() -> String {
    let s = Shape::new(256, 256, Grid::Full);
    let c = s.center();
    let (x, y) = s.along(s.hand_length);
    let hex = |[r, g, b, _]: [u8; 4]| format!("#{r:02X}{g:02X}{b:02X}");
    let edge = s.edge.map_or(String::new(), |edge| {
        format!(
            r#"<rect x="{0}" y="{0}" width="{1}" height="{1}" rx="{2}" fill="none" stroke="{3}" stroke-width="{4}"/>"#,
            s.tile_inset + edge / 2.,
            s.size - 2. * s.tile_inset - edge,
            s.tile_radius - edge / 2.,
            hex(EDGE),
            edge,
        )
    });
    let hub = s.hub.map_or(String::new(), |hub| {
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
            r#"<line x1="{c}" y1="{c}" x2="{x:.2}" y2="{y:.2}" stroke="{accent}" stroke-width="{hand}" stroke-linecap="round"/>{hub}"#,
            "</svg>\n",
        ),
        inset = s.tile_inset,
        side = s.size - 2. * s.tile_inset,
        rx = s.tile_radius,
        tile = hex(TILE),
        edge = edge,
        c = c,
        ring = s.ring_radius,
        ink = hex(INK),
        stroke = s.stroke,
        x = x,
        y = y,
        accent = hex(ACCENT),
        hand = s.hand_width,
        hub = hub,
    )
}

#[cfg(test)]
mod tests;
