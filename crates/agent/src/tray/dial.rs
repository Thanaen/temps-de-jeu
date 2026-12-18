//! Le cadran de l'icône, dessiné pixel par pixel avec un anticrénelage par
//! distance signée : aucune image à livrer, et toutes les tailles.

use tdj_core::raster::{capsule, disc, draw, over, ring, toward_two_o_clock};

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
    let center = (s / 2., s / 2.);
    let ring_radius = s * 0.40;
    let stroke = s * 0.11;
    // Aiguille vers deux heures ; sa pointe s'arrête à plus d'un trait de
    // l'anneau, pour ne pas s'y souder à 16 px.
    let tip = toward_two_o_clock(center, ring_radius - stroke * 1.9);
    draw(size, |p| {
        let mut pixel = [0f32; 4];
        over(&mut pixel, DIAL, ring(p, center, ring_radius, stroke));
        if playing {
            over(&mut pixel, LIVE, disc(p, center, s * 0.19));
        } else {
            let hand = capsule(p, center, tip, stroke).max(disc(p, center, s * 0.09));
            over(&mut pixel, DIAL, hand);
        }
        pixel
    })
}

#[cfg(test)]
mod tests;
