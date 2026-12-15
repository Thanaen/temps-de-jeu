//! Teinte d'une jaquette (#115) : la couleur que l'accueil donne au jeu
//! dans ses barres. C'est la couleur la plus chromatique de l'image,
//! pondérée par la surface qu'elle couvre, lue en OKLCH. L'interface la
//! ramène ensuite à la clarté et à la chroma de son thème : seules la
//! teinte et la chroma comptent ici.

/// Sous cette chroma (OKLCH), un pixel est un gris : il ne vote pour
/// aucune teinte, et une jaquette dont la meilleure couleur n'atteint pas
/// ce seuil est neutre.
const NEUTRAL_CHROMA: f64 = 0.04;

/// Largeur d'une case de teinte, en degrés.
const BIN_DEGREES: f64 = 15.0;
const BINS: usize = 24;

/// Teinte et chroma OKLCH d'une jaquette qui a une couleur.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverTint {
    /// Teinte en degrés, de 0 (compris) à 360 (exclu).
    pub hue: f64,
    /// Chroma, au moins 0,04 : en dessous, la jaquette est neutre.
    pub chroma: f64,
}

impl CoverTint {
    /// La teinte des pixels d'une image (sRGB) ; `None` pour une image
    /// neutre (grise, ou vide), à qui l'interface donne une teinte de
    /// repli.
    ///
    /// Les pixels colorés se rangent par teinte, par cases de 15° ; chaque
    /// case est jugée avec ses deux voisines, pour qu'une couleur à cheval
    /// sur deux cases ne se divise pas. La gagnante a la plus grande chroma
    /// moyenne fois le nombre de ses pixels : un fond terne mais coloré et
    /// étendu peut battre un petit motif vif, et l'inverse. Deux couleurs à
    /// moins de 45° l'une de l'autre se mêlent.
    pub fn of_pixels(pixels: impl IntoIterator<Item = [u8; 3]>) -> Option<CoverTint> {
        let mut bins = [Bin::default(); BINS];
        for rgb in pixels {
            let [_, a, b] = oklab(rgb);
            if a.hypot(b) < NEUTRAL_CHROMA {
                continue;
            }
            let bin = &mut bins[(degrees(b.atan2(a)) / BIN_DEGREES) as usize % BINS];
            bin.a += a;
            bin.b += b;
            bin.count += 1;
        }
        (0..BINS)
            .map(|i| window(&bins, i))
            .filter(|bin| bin.count > 0)
            .map(|bin| {
                let n = f64::from(bin.count);
                let (a, b) = (bin.a / n, bin.b / n);
                let tint = CoverTint {
                    hue: degrees(b.atan2(a)),
                    chroma: a.hypot(b),
                };
                (tint.chroma * n, tint)
            })
            .max_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, tint)| tint)
            .filter(|tint| tint.chroma >= NEUTRAL_CHROMA)
    }
}

/// Une couleur OKLCH : clarté de 0 à 1, chroma, teinte en degrés.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

impl Oklch {
    pub fn from_srgb(rgb: [u8; 3]) -> Oklch {
        let [l, a, b] = oklab(rgb);
        Oklch {
            l,
            c: a.hypot(b),
            h: degrees(b.atan2(a)),
        }
    }

    /// La couleur en sRGB. Hors de ce que l'écran montre, la chroma baisse
    /// jusqu'à ce qu'elle y entre : la teinte et la clarté restent.
    pub fn to_srgb(self) -> [u8; 3] {
        let mut c = self.c;
        loop {
            let linear = linear_rgb(Oklch { c, ..self });
            if linear.iter().all(|v| (-1e-4..=1.0 + 1e-4).contains(v)) || c <= 0.0 {
                return to_srgb(linear);
            }
            c = (c - 0.005).max(0.0);
        }
    }

    /// L'écart perçu entre deux couleurs (distance dans OKLab).
    pub fn distance(self, other: Oklch) -> f64 {
        let [a1, b1] = self.ab();
        let [a2, b2] = other.ab();
        (self.l - other.l).hypot(a1 - a2).hypot(b1 - b2)
    }

    fn ab(self) -> [f64; 2] {
        let h = self.h.to_radians();
        [self.c * h.cos(), self.c * h.sin()]
    }
}

/// OKLCH en sRGB linéaire, sans borne.
fn linear_rgb(color: Oklch) -> [f64; 3] {
    let [a, b] = color.ab();
    let l = (color.l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (color.l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (color.l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

/// Somme des pixels d'une case de teinte.
#[derive(Debug, Clone, Copy, Default)]
struct Bin {
    a: f64,
    b: f64,
    count: u32,
}

/// La case `i` et ses deux voisines, autour du cercle.
fn window(bins: &[Bin; BINS], i: usize) -> Bin {
    [(i + BINS - 1) % BINS, i, (i + 1) % BINS]
        .map(|k| bins[k])
        .into_iter()
        .fold(Bin::default(), |sum, bin| Bin {
            a: sum.a + bin.a,
            b: sum.b + bin.b,
            count: sum.count + bin.count,
        })
}

/// Un angle en radians, en degrés de 0 (compris) à 360 (exclu) :
/// `rem_euclid` peut rendre 360 pour un angle infime sous zéro.
fn degrees(radians: f64) -> f64 {
    let degrees = radians.to_degrees().rem_euclid(360.0);
    if degrees < 360.0 { degrees } else { 0.0 }
}

/// Une couleur sRGB en OKLab (L, a, b), d'après la définition de
/// Björn Ottosson.
fn oklab(rgb: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = to_linear(rgb);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

/// Une couleur sRGB en lumière linéaire, de 0 à 1.
pub fn to_linear(rgb: [u8; 3]) -> [f64; 3] {
    rgb.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// L'inverse de [`to_linear`], hors de 0 à 1 ramené au bord.
pub fn to_srgb(linear: [f64; 3]) -> [u8; 3] {
    linear.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    })
}

#[cfg(test)]
mod tests;
