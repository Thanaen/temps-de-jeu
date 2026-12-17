use super::*;

fn pixels(points: u32, pixels: u32, grid: Grid) -> Vec<u8> {
    Render {
        points,
        pixels,
        grid,
    }
    .rgba()
}

fn at(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * size + x) * 4) as usize;
    pixels[i..i + 4].try_into().unwrap()
}

/// Part d'encre (de la tuile à l'anneau) dans le canal vert, où les deux
/// couleurs sont les plus éloignées.
fn ink(pixel: [u8; 4]) -> f32 {
    (f32::from(pixel[1]) - f32::from(TILE[1])) / (f32::from(INK[1]) - f32::from(TILE[1]))
}

const DELIVERED: [u32; 11] = [16, 20, 22, 24, 32, 40, 48, 64, 128, 256, 512];

#[test]
fn the_ring_edge_falls_on_the_pixel_grid() {
    for size in DELIVERED {
        let pixels = pixels(size, size, Grid::Full);
        let x = size / 2;
        // Sous le contour de la tuile, s'il y en a un.
        let top = (size / 16..size / 2)
            .find(|&y| ink(at(&pixels, size, x, y)) > 0.05)
            .unwrap_or_else(|| panic!("pas d'anneau à {size} px"));
        // Le bord est net : le premier pixel de l'anneau est plein.
        assert!(
            ink(at(&pixels, size, x, top)) > 0.9,
            "{size} px : bord flou ({:?})",
            at(&pixels, size, x, top)
        );
    }
}

#[test]
fn the_tile_runs_to_the_edge_at_every_size() {
    for size in DELIVERED {
        let pixels = pixels(size, size, Grid::Full);
        // Pas de liseré transparent au milieu des côtés.
        assert_eq!(at(&pixels, size, size / 2, 0)[3], 255, "{size} px");
        assert_eq!(at(&pixels, size, 0, size / 2)[3], 255, "{size} px");
        // Coins arrondis.
        assert!(at(&pixels, size, 0, 0)[3] < 128, "{size} px");
    }
}

#[test]
fn the_hand_stays_clear_of_the_ring_at_16_px() {
    let size = 16;
    let pixels = pixels(size, size, Grid::Full);
    // L'orange reste à plus d'un demi-pixel du bord intérieur de l'anneau
    // (rayon 4), et l'aiguille est bien là, vers deux heures.
    for y in 0..size {
        for x in 0..size {
            let [r, g, ..] = at(&pixels, size, x, y);
            let from_center =
                ((x as f32 + 0.5 - 8.).powi(2) + (y as f32 + 0.5 - 8.).powi(2)).sqrt();
            if u16::from(r) > u16::from(g) + 60 {
                assert!(from_center < 3.5, "orange en ({x}, {y})");
            }
        }
    }
    // Le bout arrondi ne déborde pas vers huit heures.
    assert_eq!(at(&pixels, size, 7, 8), TILE);
    let [r, g, ..] = at(&pixels, size, 9, 6);
    assert!(
        u16::from(r) > u16::from(g) + 60,
        "pas d'aiguille vers deux heures"
    );
}

#[test]
fn the_hand_points_to_two_o_clock_in_the_accent() {
    let size = 64;
    let pixels = pixels(size, size, Grid::Full);
    // Entre le centre et l'anneau, vers deux heures : l'aiguille ; vers huit
    // heures : la tuile.
    assert_eq!(at(&pixels, size, 40, 27), ACCENT);
    assert_eq!(at(&pixels, size, 23, 39), TILE);
}

#[test]
fn no_hub_on_20_pixels_and_below() {
    let hub = |points: u32, size: u32, grid: Grid| {
        let pixels = pixels(points, size, grid);
        // Près du centre, du côté opposé à l'aiguille, hors du bout arrondi
        // de l'aiguille.
        at(&pixels, size, size / 2 - 2, size / 2 + 1)[0] > TILE[0]
    };
    assert!(!hub(20, 20, Grid::Full));
    assert!(hub(32, 32, Grid::Full));
    // Le 16 points Retina, sur 32 pixels, a le moyeu du 32.
    assert!(hub(16, 32, Grid::MacOs));
}

#[test]
fn the_tile_edge_starts_at_48_points() {
    let edge = |size: u32| at(&pixels(size, size, Grid::Full), size, size / 2, 0) == EDGE;
    assert!(!edge(40));
    assert!(edge(48));
    assert!(edge(256));
}

#[test]
fn the_macos_grid_leaves_a_transparent_margin() {
    let size = 1024;
    let pixels = pixels(512, size, Grid::MacOs);
    assert_eq!(at(&pixels, size, size / 2, 50)[3], 0);
    assert_eq!(at(&pixels, size, size / 2, 105), EDGE);
}

#[test]
fn the_svg_uses_the_logo_colours() {
    let svg = svg();
    assert!(svg.starts_with("<svg") && svg.ends_with("</svg>\n"));
    for color in ["#14171A", "#39414A", "#F3F5F6", "#FF7A1A"] {
        assert!(svg.contains(color), "{color}");
    }
}
