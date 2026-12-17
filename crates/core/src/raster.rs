//! Dessin pixel par pixel avec un anticrénelage par distance signée : des
//! icônes sans image à livrer, à toutes les tailles.

/// Part d'un pixel couverte par une forme, d'après la distance signée de
/// son centre au bord : un demi-pixel d'anticrénelage de chaque côté.
pub fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

/// Distance du point `p` au segment `a`–`b`.
pub fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0., 1.);
    ((ap.0 - t * ab.0).powi(2) + (ap.1 - t * ab.1).powi(2)).sqrt()
}

/// Compose `color`, à l'opacité `alpha`, par-dessus `pixel` (couleurs non
/// prémultipliées, de 0 à 1).
pub fn over(pixel: &mut [f32; 4], color: [u8; 4], alpha: f32) {
    let a = alpha * f32::from(color[3]) / 255.;
    let out_a = a + pixel[3] * (1. - a);
    if out_a <= 0. {
        return;
    }
    for c in 0..3 {
        let src = f32::from(color[c]) / 255.;
        pixel[c] = (src * a + pixel[c] * pixel[3] * (1. - a)) / out_a;
    }
    pixel[3] = out_a;
}

/// Une image RVBA de `size` de côté, chaque pixel donné par `paint` au
/// centre `(x + 0,5, y + 0,5)`.
pub fn draw(size: u32, paint: impl Fn((f32, f32)) -> [f32; 4]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let pixel = paint((x as f32 + 0.5, y as f32 + 0.5));
            pixels.extend(pixel.map(|value| (value * 255.).round() as u8));
        }
    }
    pixels
}

/// Distance d'un point à un autre.
pub fn distance(p: (f32, f32), q: (f32, f32)) -> f32 {
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

/// Couverture d'un disque de rayon `radius`.
pub fn disc(p: (f32, f32), center: (f32, f32), radius: f32) -> f32 {
    coverage(distance(p, center) - radius)
}

/// Couverture d'un anneau : un cercle de rayon `radius` tracé d'un trait de
/// largeur `stroke`, centré sur le cercle.
pub fn ring(p: (f32, f32), center: (f32, f32), radius: f32, stroke: f32) -> f32 {
    coverage((distance(p, center) - radius).abs() - stroke / 2.)
}

/// Couverture d'un trait de `a` à `b`, de largeur `width`, à bouts ronds.
pub fn capsule(p: (f32, f32), a: (f32, f32), b: (f32, f32), width: f32) -> f32 {
    coverage(segment_distance(p, a, b) - width / 2.)
}

/// Le point à `length` de `center` vers deux heures, la direction de
/// l'aiguille du cadran (y vers le bas).
pub fn toward_two_o_clock(center: (f32, f32), length: f32) -> (f32, f32) {
    let angle = std::f32::consts::FRAC_PI_6;
    (
        center.0 + length * angle.cos(),
        center.1 - length * angle.sin(),
    )
}
