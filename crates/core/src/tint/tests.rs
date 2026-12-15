use super::*;

fn image(parts: &[([u8; 3], usize)]) -> Vec<[u8; 3]> {
    parts
        .iter()
        .flat_map(|&(rgb, n)| std::iter::repeat_n(rgb, n))
        .collect()
}

/// La teinte de `pixels`, à 1° près, et sa chroma, à 0,005 près.
fn tint_near(pixels: Vec<[u8; 3]>, hue: f64, chroma: f64) {
    let tint = CoverTint::of_pixels(pixels).expect("une couleur");
    let turn = (tint.hue - hue).rem_euclid(360.0);
    assert!(
        turn.min(360.0 - turn) < 1.0 && (tint.chroma - chroma).abs() < 0.005,
        "{tint:?}, attendu H {hue} C {chroma}"
    );
}

/// Valeurs de référence d'OKLab pour le rouge sRGB pur : L 0,628,
/// a 0,225, b 0,126 (OKLCH C 0,258, H 29,2).
#[test]
fn pure_red_reads_as_its_reference_oklch() {
    let [l, a, b] = oklab([255, 0, 0]);
    assert!((l - 0.627_955).abs() < 1e-4, "{l}");
    assert!((a - 0.224_863).abs() < 1e-4, "{a}");
    assert!((b - 0.125_846).abs() < 1e-4, "{b}");
    tint_near(vec![[255, 0, 0]], 29.23, 0.2577);
}

#[test]
fn a_grey_or_empty_cover_is_neutral() {
    assert_eq!(
        CoverTint::of_pixels(image(&[([20, 20, 20], 50), ([200, 200, 200], 50)])),
        None
    );
    assert_eq!(CoverTint::of_pixels([]), None);
}

/// La surface compte : un fond bleu marine (H ≈ 264°, C ≈ 0,12) sur les
/// trois quarts de l'image bat un motif rouge plus vif sur un quart, et
/// un petit motif rouge (H ≈ 26°, C ≈ 0,22) bat un fond presque gris.
#[test]
fn the_colour_covering_the_most_wins_weighted_by_its_chroma() {
    let navy = [40, 70, 140];
    let red = [220, 30, 40];
    tint_near(image(&[(navy, 75), (red, 25)]), 264.3, 0.122);
    tint_near(image(&[([120, 125, 130], 90), (red, 10)]), 26.0, 0.219);
}

/// Une couleur à cheval sur deux cases de teinte, ou sur 0°, reste une
/// seule couleur.
#[test]
fn a_colour_across_hue_bins_or_zero_stays_one() {
    // Deux roses de part et d'autre de 0°, plus un peu de vert.
    let tint = CoverTint::of_pixels(image(&[
        ([200, 60, 120], 35),
        ([210, 70, 100], 35),
        ([60, 160, 80], 30),
    ]))
    .unwrap();
    assert!(!(20.0..340.0).contains(&tint.hue), "{tint:?}");
}

#[test]
fn oklch_goes_to_srgb_and_back() {
    for rgb in [
        [255, 0, 0],
        [40, 70, 140],
        [200, 200, 200],
        [0, 0, 0],
        [255, 255, 255],
    ] {
        assert_eq!(Oklch::from_srgb(rgb).to_srgb(), rgb);
    }
}

/// Une chroma que l'écran ne peut pas montrer baisse ; la teinte reste.
#[test]
fn an_out_of_gamut_colour_loses_chroma_not_hue() {
    let wanted = Oklch {
        l: 0.72,
        c: 0.4,
        h: 150.0,
    };
    let shown = Oklch::from_srgb(wanted.to_srgb());
    assert!(shown.c < 0.4 && shown.c > 0.1, "{shown:?}");
    assert!(
        (shown.h - 150.0).abs() < 2.0 && (shown.l - 0.72).abs() < 0.01,
        "{shown:?}"
    );
}

#[test]
fn the_distance_is_zero_for_the_same_colour_and_grows_with_hue() {
    let a = Oklch {
        l: 0.7,
        c: 0.1,
        h: 30.0,
    };
    assert_eq!(a.distance(a), 0.0);
    let near = Oklch { h: 40.0, ..a };
    let far = Oklch { h: 210.0, ..a };
    assert!(a.distance(near) < a.distance(far));
    assert!((a.distance(far) - 0.2).abs() < 1e-9);
}
