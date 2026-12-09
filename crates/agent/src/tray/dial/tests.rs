use super::*;

fn alpha(pixels: &[u8], size: u32, x: u32, y: u32) -> u8 {
    pixels[((y * size + x) * 4 + 3) as usize]
}

#[test]
fn the_dial_is_a_ring_with_a_hand_on_a_clear_ground() {
    let size = 32;
    let pixels = pixels(size, false);
    assert_eq!(pixels.len(), (size * size * 4) as usize);
    // Coins vides, anneau plein en haut, vide entre l'anneau et le centre
    // du côté opposé à l'aiguille, centre marqué.
    assert_eq!(alpha(&pixels, size, 0, 0), 0);
    assert_eq!(alpha(&pixels, size, 31, 31), 0);
    assert_eq!(alpha(&pixels, size, 16, 3), 255);
    assert_eq!(alpha(&pixels, size, 10, 22), 0);
    assert_eq!(alpha(&pixels, size, 16, 16), 255);
}

#[test]
fn a_session_shows_on_the_dial() {
    let size = 32;
    let (idle, playing) = (pixels(size, false), pixels(size, true));
    assert_ne!(idle, playing);
    // La forme change, pas seulement la couleur (gabarit monochrome sous
    // macOS) : un point plein au centre, plus d'aiguille vers deux heures.
    let hub = |pixels: &[u8]| {
        (8..24)
            .filter(|&x| alpha(pixels, size, x, 16) == 255)
            .count()
    };
    assert!(
        hub(&playing) >= 2 * hub(&idle),
        "{} {}",
        hub(&playing),
        hub(&idle)
    );
    let mirrored = |pixels: &[u8]| alpha(pixels, size, 20, 13) == alpha(pixels, size, 11, 18);
    assert!(!mirrored(&idle), "l'aiguille rompt la symétrie");
    assert!(mirrored(&playing), "le point est rond");
    let center = &playing[((16 * size + 16) * 4) as usize..][..3];
    assert_eq!(center, &LIVE[..3]);
}
