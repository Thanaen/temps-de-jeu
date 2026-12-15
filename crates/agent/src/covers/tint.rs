//! Teinte des jaquettes enregistrées (#115), lue par l'accueil pour la
//! couleur de chaque jeu dans ses barres.

use std::io::{BufRead, BufReader};
use std::path::Path;

use image::DynamicImage;
use tdj_core::tint::CoverTint;
use tdj_net::metadata::Cover;

use super::shrink;

/// Sous cette opacité, un pixel ne compte pas : c'est le fond de l'image.
const OPAQUE: u8 = 128;

/// La teinte de la jaquette `path`. Illisible, démesurée ou animée, elle
/// est neutre : l'interface lui donne une teinte de repli, et elle n'est
/// pas relue à chaque démarrage.
pub(super) fn of_file(path: &Path) -> CoverTint {
    read(path).unwrap_or(CoverTint::NEUTRAL)
}

fn read(path: &Path) -> Option<CoverTint> {
    let mut reader = BufReader::new(std::fs::File::open(path).ok()?);
    let format = Cover::from_bytes(reader.fill_buf().ok()?.to_vec())?.format;
    let image = DynamicImage::from_decoder(shrink::decoder(reader, format)?).ok()?;
    let pixels = image.to_rgba8();
    Some(CoverTint::of_pixels(
        pixels
            .pixels()
            .filter(|pixel| pixel.0[3] >= OPAQUE)
            .map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]]),
    ))
}
