use super::*;

fn image(parts: &[([u8; 3], usize)]) -> Vec<[u8; 3]> {
    parts
        .iter()
        .flat_map(|&(rgb, n)| std::iter::repeat_n(rgb, n))
        .collect()
}

fn close(tint: CoverTint, hue: f32, chroma: f32) -> bool {
    let turn = (tint.hue - hue).rem_euclid(360.0);
    turn.min(360.0 - turn) < 1.0 && (tint.chroma - chroma).abs() < 0.005
}

/// Valeurs de référence d'OKLCH : rouge sRGB pur, L 0,628, C 0,258, H 29,2.
#[test]
fn pure_red_reads_as_its_reference_oklch() {
    let [l, a, b] = oklab([255, 0, 0]);
    assert!((l - 0.628).abs() < 0.001, "{l}");
    let tint = CoverTint::of_pixels([[255, 0, 0]]);
    assert!(close(tint, 29.23, 0.2577), "{tint:?} {a} {b}");
}

#[test]
fn a_grey_or_empty_cover_is_neutral() {
    assert_eq!(
        CoverTint::of_pixels(image(&[([20, 20, 20], 50), ([200, 200, 200], 50)])),
        CoverTint::NEUTRAL
    );
    assert_eq!(CoverTint::of_pixels([]), CoverTint::NEUTRAL);
    assert!(CoverTint::NEUTRAL.is_neutral());
}

/// La surface compte : un fond bleu sur les trois quarts de l'image bat un
/// motif rouge plus vif sur un quart, et un petit motif vif bat un fond
/// presque gris.
#[test]
fn the_colour_covering_the_most_wins_weighted_by_its_chroma() {
    let navy = [40, 70, 140];
    let red = [220, 30, 40];
    let blue = CoverTint::of_pixels([navy]);
    let tint = CoverTint::of_pixels(image(&[(navy, 75), (red, 25)]));
    assert!(close(tint, blue.hue, blue.chroma), "{tint:?} {blue:?}");

    let greyish = [120, 125, 130];
    let tint = CoverTint::of_pixels(image(&[(greyish, 90), (red, 10)]));
    let vivid = CoverTint::of_pixels([red]);
    assert!(close(tint, vivid.hue, vivid.chroma), "{tint:?} {vivid:?}");
}

/// Une couleur à cheval sur deux cases de teinte, ou sur 0°, reste une
/// seule couleur.
#[test]
fn a_colour_across_two_hue_bins_stays_one() {
    // Deux roses de part et d'autre de 0° (OKLCH H ≈ 355° et ≈ 5°).
    let tint = CoverTint::of_pixels(image(&[([200, 60, 120], 50), ([210, 70, 100], 50)]));
    let turn = tint.hue.rem_euclid(360.0);
    assert!(!(20.0..340.0).contains(&turn), "{tint:?}");
    // Un peu de vert ne gagne pas contre la moitié rose.
    let tint = CoverTint::of_pixels(image(&[
        ([200, 60, 120], 35),
        ([210, 70, 100], 35),
        ([60, 160, 80], 30),
    ]));
    assert!(!(20.0..340.0).contains(&tint.hue), "{tint:?}");
}
