//! Teinte des jaquettes (#115), lue par l'accueil pour la couleur de
//! chaque jeu dans ses barres.

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageDecoder};
use tdj_core::tint::CoverTint;
use tdj_net::metadata::Cover;

use super::decode;

/// Sous cette opacité, un pixel ne compte pas : c'est le fond de l'image.
const OPAQUE: u8 = 128;

/// La teinte d'une jaquette reçue. `None` pour une jaquette neutre, et
/// aussi pour une jaquette illisible, démesurée ou animée : l'interface
/// leur donne une teinte de repli.
pub(super) fn of_cover(cover: &Cover) -> Option<CoverTint> {
    of_image(decode::decoder(Cursor::new(&cover.bytes), cover.format)?)
}

/// La teinte de la jaquette enregistrée `path`, comme [`of_cover`].
pub(super) fn of_file(path: &Path) -> Option<CoverTint> {
    let (reader, format) = decode::file(path)?;
    of_image(decode::decoder(reader, format)?)
}

fn of_image(decoder: Box<dyn ImageDecoder + '_>) -> Option<CoverTint> {
    let pixels = DynamicImage::from_decoder(decoder).ok()?.to_rgba8();
    CoverTint::of_pixels(
        pixels
            .pixels()
            .filter(|pixel| pixel.0[3] >= OPAQUE)
            .map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]]),
    )
}
