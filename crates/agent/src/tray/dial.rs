//! Le cadran de l'icône, dessiné pixel par pixel avec un anticrénelage par
//! distance signée : aucune image à livrer, et toutes les tailles.

/// Couleurs RVBA de l'icône. Sous macOS, l'image est un gabarit : seule son
/// opacité compte, la barre des menus la colore.
#[cfg(target_os = "macos")]
const DIAL: [u8; 4] = [0, 0, 0, 255];
#[cfg(target_os = "macos")]
const LIVE: [u8; 4] = [0, 0, 0, 255];
/// Le thème de la barre est inconnu : un gris et l'orange du présent, entre
/// les tokens des deux thèmes, gardent 3:1 sur une barre claire comme sombre
/// (#F3F3F3 et #1F1F1F).
#[cfg(not(target_os = "macos"))]
const DIAL: [u8; 4] = [0x74, 0x7D, 0x87, 255];
#[cfg(not(target_os = "macos"))]
const LIVE: [u8; 4] = [0xD9, 0x56, 0x0A, 255];

/// Un cadran : un anneau et une aiguille. Pendant une session, l'aiguille
/// laisse place au point « En cours », plein, dans la couleur du présent : la
/// forme change, pas seulement la couleur (gabarit monochrome sous macOS).
pub fn pixels(size: u32, playing: bool) -> Vec<u8> {
    let s = size as f32;
    let center = s / 2.;
    let ring_radius = s * 0.40;
    let stroke = s * 0.11;
    // Aiguille vers deux heures ; sa pointe s'arrête à plus d'un trait de
    // l'anneau, pour ne pas s'y souder à 16 px.
    let angle = std::f32::consts::FRAC_PI_6;
    let length = ring_radius - stroke * 1.9;
    let tip = (center + length * angle.cos(), center - length * angle.sin());

    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let from_center = ((p.0 - center).powi(2) + (p.1 - center).powi(2)).sqrt();
            let ring = coverage((from_center - ring_radius).abs() - stroke / 2.);
            let mut pixel = [0f32; 4];
            over(&mut pixel, DIAL, ring);
            if playing {
                over(&mut pixel, LIVE, coverage(from_center - s * 0.19));
            } else {
                let hand = coverage(segment_distance(p, (center, center), tip) - stroke / 2.)
                    .max(coverage(from_center - s * 0.09));
                over(&mut pixel, DIAL, hand);
            }
            let at = ((y * size + x) * 4) as usize;
            for (out, value) in pixels[at..at + 4].iter_mut().zip(pixel) {
                *out = (value * 255.).round() as u8;
            }
        }
    }
    pixels
}

/// Part d'un pixel couverte par une forme, d'après la distance signée de
/// son centre au bord : un demi-pixel d'anticrénelage de chaque côté.
fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0., 1.)
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1)).clamp(0., 1.);
    ((ap.0 - t * ab.0).powi(2) + (ap.1 - t * ab.1).powi(2)).sqrt()
}

/// Compose `color`, à l'opacité `alpha`, par-dessus `pixel` (couleurs non
/// prémultipliées, de 0 à 1).
fn over(pixel: &mut [f32; 4], color: [u8; 4], alpha: f32) {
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

#[cfg(test)]
mod tests;
