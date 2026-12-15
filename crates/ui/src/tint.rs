//! Couleur de chaque jeu dans les barres de l'accueil (#115,
//! design-system.md, section 4, « Barres par jeu »).
//!
//! La couleur vient de la jaquette, que l'agent a lue ([`CoverTint`]) ; le
//! thème la ramène à une même clarté (OKLCH L 0,72 en sombre, 0,59 en
//! clair) et à une chroma de 0,07 à 0,11, pour que les jeux pèsent autant
//! les uns que les autres et que l'accent reste à aujourd'hui :
//! - une teinte à moins de 25° de l'accent passe à 0,07 de chroma au plus,
//!   un peu plus sombre (un brun rouille, jamais un orange vif) ;
//! - un jeu sans jaquette, ou à jaquette presque grise (chroma sous 0,07),
//!   prend une teinte d'une palette fixe sans orange ni jaune, choisie par
//!   son identifiant pour rester la même d'une semaine à l'autre ;
//! - deux jeux trop proches (écart OKLab sous 0,08, mesuré sur la couleur
//!   que l'écran montre, ou sous 0,05 pour un deutéranope) : le moins joué
//!   change de clarté, ou prend la palette de repli si aucune clarté ne
//!   suffit.
//!
//! Le gris reste aux jeux hors de la liste, réunis en un seul morceau.

use std::collections::HashMap;

use gpui::Rgba;
use tdj_core::tint::{CoverTint, Oklch};
use tdj_store::GameId;

use crate::theme::Colors;

const LIGHTNESS_DARK: f64 = 0.72;
const LIGHTNESS_LIGHT: f64 = 0.59;
const CHROMA_MIN: f64 = 0.07;
const CHROMA_MAX: f64 = 0.11;
/// Une jaquette moins colorée que ça n'a pas de couleur à elle : un brun
/// grisé ou un kaki ne distinguerait pas son jeu.
const FAINT_CHROMA: f64 = 0.07;
/// Une teinte plus proche de l'accent que cet angle est ramenée au brun.
const NEAR_ACCENT_DEGREES: f64 = 25.0;
const NEAR_ACCENT_CHROMA: f64 = 0.07;
const NEAR_ACCENT_DARKER: f64 = 0.04;
/// Sous cet écart, deux jeux se confondent…
const DISTINCT: f64 = 0.08;
/// … et pour un deutéranope, sous celui-ci.
const DISTINCT_DEUTAN: f64 = 0.05;
/// Ce que change la clarté d'un jeu trop proche d'un autre, dans l'ordre.
const LIGHTNESS_SHIFTS: [f64; 3] = [0.0, -0.12, 0.12];
/// Palette de repli : bleu, indigo, rose, vert, violet, bleu ciel.
const FALLBACK_HUES: [f64; 6] = [200.0, 265.0, 350.0, 150.0, 320.0, 235.0];
const FALLBACK_CHROMA: f64 = 0.11;

/// La couleur de chaque jeu de `ranked` (du plus joué au moins joué), pour
/// le thème `colors`.
pub fn game_tints(
    ranked: &[GameId],
    covers: &HashMap<GameId, CoverTint>,
    colors: &Colors,
) -> HashMap<GameId, Rgba> {
    let dark = Oklch::from_srgb(bytes(colors.bg_app)).l < 0.5;
    let lightness = if dark {
        LIGHTNESS_DARK
    } else {
        LIGHTNESS_LIGHT
    };
    let accent = Oklch::from_srgb(bytes(colors.accent)).h;
    let mut taken: Vec<[u8; 3]> = Vec::with_capacity(ranked.len());
    ranked
        .iter()
        .map(|&game| {
            let palette = palette(game, lightness);
            let own = covers
                .get(&game)
                .filter(|tint| tint.chroma >= FAINT_CHROMA)
                .map(|tint| {
                    away_from_accent(
                        Oklch {
                            l: lightness,
                            c: tint.chroma.clamp(CHROMA_MIN, CHROMA_MAX),
                            h: tint.hue,
                        },
                        accent,
                    )
                });
            // Sa couleur, plus claire ou plus sombre, puis la palette ; sans
            // couleur à lui, la palette, puis sa teinte plus claire ou plus
            // sombre.
            let candidates: Vec<Oklch> = match own {
                Some(own) => shifted(own).into_iter().chain(palette).collect(),
                None => palette.into_iter().chain(shifted(palette[0])).collect(),
            };
            // Comparée telle que l'écran la montre : hors de sRGB, la chroma
            // baisse, et l'écart se mesure sur ce qui reste.
            let [r, g, b] = candidates
                .iter()
                .map(|color| color.to_srgb())
                .find(|rgb| distinct(*rgb, &taken))
                .unwrap_or_else(|| candidates[0].to_srgb());
            taken.push([r, g, b]);
            (game, gpui::rgb(u32::from_be_bytes([0, r, g, b])))
        })
        .collect()
}

/// Une teinte proche de l'accent devient un brun, un peu plus sombre.
fn away_from_accent(color: Oklch, accent: f64) -> Oklch {
    if turn(color.h, accent) >= NEAR_ACCENT_DEGREES {
        return color;
    }
    Oklch {
        l: color.l - NEAR_ACCENT_DARKER,
        c: color.c.min(NEAR_ACCENT_CHROMA),
        ..color
    }
}

fn shifted(color: Oklch) -> [Oklch; 3] {
    LIGHTNESS_SHIFTS.map(|shift| Oklch {
        l: color.l + shift,
        ..color
    })
}

/// La palette de repli, à partir de la teinte de l'identifiant du jeu, pour
/// qu'un jeu garde la sienne d'une semaine à l'autre.
fn palette(game: GameId, lightness: f64) -> [Oklch; FALLBACK_HUES.len()] {
    let start = game.0.rem_euclid(FALLBACK_HUES.len() as i64) as usize;
    std::array::from_fn(|k| Oklch {
        l: lightness,
        c: FALLBACK_CHROMA,
        h: FALLBACK_HUES[(start + k) % FALLBACK_HUES.len()],
    })
}

/// Assez loin de chaque couleur déjà prise, pour tous et pour un
/// deutéranope (le daltonisme le plus courant).
fn distinct(color: [u8; 3], taken: &[[u8; 3]]) -> bool {
    let seen = Oklch::from_srgb(color);
    let deutan = Oklch::from_srgb(deuteranopia(color));
    taken.iter().all(|&other| {
        seen.distance(Oklch::from_srgb(other)) >= DISTINCT
            && deutan.distance(Oklch::from_srgb(deuteranopia(other))) >= DISTINCT_DEUTAN
    })
}

/// La couleur vue par un deutéranope (Machado, Oliveira et Fernandes,
/// 2009, sévérité 1), en sRGB.
fn deuteranopia(rgb: [u8; 3]) -> [u8; 3] {
    const MATRIX: [[f64; 3]; 3] = [
        [0.367_322, 0.860_646, -0.227_968],
        [0.280_085, 0.672_501, 0.047_413],
        [-0.011_820, 0.042_940, 0.968_881],
    ];
    let linear = rgb.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    MATRIX.map(|row| {
        let v = (row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2]).clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    })
}

/// L'angle entre deux teintes, de 0 à 180°.
fn turn(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

fn bytes(color: Rgba) -> [u8; 3] {
    [color.r, color.g, color.b].map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
}

#[cfg(test)]
mod tests;
