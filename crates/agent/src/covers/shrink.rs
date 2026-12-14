//! Jaquettes réduites à la taille où l'interface les montre (docs/perf/
//! jaquettes.md). Le relais sert du 600 × 900 ; la plus grande jaquette
//! affichée fait 96 px de large (fiche d'un jeu). L'interface décode chaque
//! image en entier et la garde décodée tant qu'elle tourne : réduite, une
//! jaquette y prend dix fois moins de mémoire, et son fichier moins de place.

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader};
use tdj_net::metadata::{Cover, ImageFormat};

/// Largeur gardée : deux fois la plus grande jaquette affichée, pour les
/// écrans à haute densité.
pub(super) const WIDTH: u32 = 192;

/// Qualité JPEG de la jaquette réduite : sans perte visible à cette taille.
const JPEG_QUALITY: u8 = 85;

/// La jaquette réduite à [`WIDTH`] de large, dans son format, ou `None` si
/// elle n'est pas plus large ou ne se décode pas : elle est alors gardée
/// telle quelle, l'interface en montre ce qu'elle peut.
pub(super) fn shrink(cover: &Cover) -> Option<Vec<u8>> {
    let format = match cover.format {
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::WebP => image::ImageFormat::WebP,
    };
    let mut decoder = ImageReader::with_format(Cursor::new(&cover.bytes), format)
        .into_decoder()
        .ok()?;
    // Comme l'interface : l'image est d'abord tournée selon ses EXIF, que
    // le nouveau fichier ne garde pas.
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    if image.width() <= WIDTH {
        return None;
    }
    let image = image.resize(WIDTH, u32::MAX, FilterType::Lanczos3);
    let mut out = Vec::new();
    let opaque = !image.color().has_alpha();
    let written = match cover.format {
        ImageFormat::Jpeg => image
            .to_rgb8()
            .write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)),
        ImageFormat::Png if opaque => image
            .to_rgb8()
            .write_with_encoder(PngEncoder::new(&mut out)),
        ImageFormat::Png => image
            .to_rgba8()
            .write_with_encoder(PngEncoder::new(&mut out)),
        // Le seul encodeur WebP disponible est sans perte : à cette taille,
        // le fichier reste petit.
        ImageFormat::WebP if opaque => image
            .to_rgb8()
            .write_with_encoder(WebPEncoder::new_lossless(&mut out)),
        ImageFormat::WebP => image
            .to_rgba8()
            .write_with_encoder(WebPEncoder::new_lossless(&mut out)),
    };
    written.ok().map(|()| out)
}

/// Réduit les jaquettes déjà enregistrées par une version d'avant, sous le
/// même nom. Seul l'en-tête d'une jaquette déjà réduite est lu : passer
/// sur le dossier à chaque démarrage ne coûte presque rien.
pub(super) fn shrink_saved(dir: &Path, files: &[String]) -> usize {
    let mut shrunk = 0;
    for name in files {
        let path = dir.join(name);
        let wide = ImageReader::open(&path)
            .and_then(ImageReader::with_guessed_format)
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())
            .is_some_and(|(width, _)| width > WIDTH);
        if !wide {
            continue;
        }
        let Some(cover) = std::fs::read(&path).ok().and_then(Cover::from_bytes) else {
            continue;
        };
        if let Some(bytes) = shrink(&cover)
            && super::write_atomically(dir, name, &bytes).is_ok()
        {
            shrunk += 1;
        }
    }
    shrunk
}

#[cfg(test)]
mod tests;
