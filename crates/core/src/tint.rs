//! Teinte d'une jaquette (#115) : la couleur que l'accueil donne au jeu
//! dans ses barres. C'est la couleur la plus chromatique de l'image,
//! pondérée par la surface qu'elle couvre, lue en OKLCH. L'interface la
//! ramène ensuite à la clarté et à la chroma de son thème : seules la
//! teinte et la chroma comptent ici.

/// Sous cette chroma (OKLCH), un pixel est un gris : il ne vote pour
/// aucune teinte, et une jaquette dont la meilleure couleur n'atteint pas
/// ce seuil est neutre.
pub const NEUTRAL_CHROMA: f32 = 0.04;

/// Largeur d'une case de teinte, en degrés.
const BIN_DEGREES: f32 = 15.0;
const BINS: usize = 24;

/// Teinte et chroma OKLCH d'une jaquette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverTint {
    /// Teinte en degrés, de 0 à 360.
    pub hue: f32,
    /// Chroma : 0 pour une jaquette neutre (grise, ou illisible).
    pub chroma: f32,
}

impl CoverTint {
    /// Une jaquette sans couleur : l'interface lui donne une teinte de
    /// repli.
    pub const NEUTRAL: CoverTint = CoverTint {
        hue: 0.0,
        chroma: 0.0,
    };

    pub fn is_neutral(self) -> bool {
        self.chroma < NEUTRAL_CHROMA
    }

    /// La teinte des pixels d'une image (sRGB). Les pixels se rangent par
    /// teinte, par cases de 15° ; chaque case est jugée avec ses deux
    /// voisines, pour qu'une couleur à cheval sur deux cases ne se divise
    /// pas. La gagnante a la plus grande chroma moyenne fois sa part de
    /// l'image, gris compris : un fond terne et étendu peut battre un petit
    /// motif vif, et l'inverse.
    pub fn of_pixels(pixels: impl IntoIterator<Item = [u8; 3]>) -> CoverTint {
        let mut bins = [Bin::default(); BINS];
        let mut total = 0u32;
        for rgb in pixels {
            total += 1;
            let [_, a, b] = oklab(rgb);
            if a.hypot(b) < NEUTRAL_CHROMA {
                continue;
            }
            let hue = degrees(b.atan2(a));
            let bin = &mut bins[(hue / BIN_DEGREES) as usize % BINS];
            bin.a += a;
            bin.b += b;
            bin.count += 1;
        }
        if total == 0 {
            return CoverTint::NEUTRAL;
        }
        (0..BINS)
            .filter_map(|i| {
                let around = [(i + BINS - 1) % BINS, i, (i + 1) % BINS].map(|k| bins[k]);
                let count: u32 = around.iter().map(|bin| bin.count).sum();
                if count == 0 {
                    return None;
                }
                let n = count as f32;
                let a = around.iter().map(|bin| bin.a).sum::<f32>() / n;
                let b = around.iter().map(|bin| bin.b).sum::<f32>() / n;
                let tint = CoverTint {
                    hue: degrees(b.atan2(a)),
                    chroma: a.hypot(b),
                };
                Some((tint.chroma * n / total as f32, tint))
            })
            .max_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, tint)| tint)
            .filter(|tint| !tint.is_neutral())
            .unwrap_or(CoverTint::NEUTRAL)
    }
}

/// Un angle en radians, en degrés de 0 (compris) à 360 (exclu) :
/// `rem_euclid` peut rendre 360 pour un angle infime sous zéro.
fn degrees(radians: f32) -> f32 {
    let degrees = radians.to_degrees().rem_euclid(360.0);
    if degrees < 360.0 { degrees } else { 0.0 }
}

#[derive(Debug, Clone, Copy, Default)]
struct Bin {
    a: f32,
    b: f32,
    count: u32,
}

/// Une couleur sRGB en OKLab (L, a, b), d'après la définition de
/// Björn Ottosson.
pub fn oklab([r, g, b]: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

#[cfg(test)]
mod tests;
