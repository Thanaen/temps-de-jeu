//! Jaquettes enregistrées à la largeur où l'interface les montre
//! ([`COVER_SAVED_WIDTH`], docs/perf/jaquettes.md) : l'interface décode
//! chaque image en entier et la garde tant qu'elle tourne.

use std::io::{BufRead, Cursor, Seek};
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder};
use tdj_net::metadata::{Cover, ImageFormat};
use tdj_store::COVER_SAVED_WIDTH;

use super::decode;
use crate::report;

/// Qualité JPEG de la jaquette réduite : sans perte visible à cette taille.
const JPEG_QUALITY: u8 = 85;

/// Réduit la jaquette à [`COVER_SAVED_WIDTH`] de large ; vrai si elle l'a
/// été. Une jaquette plus étroite, animée, démesurée ou illisible est
/// gardée telle quelle : l'interface en montre ce qu'elle peut.
///
/// Une jaquette WebP opaque devient un JPEG : le seul encodeur WebP
/// disponible est sans perte, et ferait grossir le fichier.
pub(super) fn cover(cover: &mut Cover) -> bool {
    let Some(decoder) = wide_decoder(Cursor::new(&cover.bytes), cover.format) else {
        return false;
    };
    let Some((bytes, format)) = shrunk(decoder, cover.format) else {
        return false;
    };
    cover.bytes = bytes;
    cover.format = format;
    true
}

/// Réduit les jaquettes enregistrées par une version d'avant, sous le même
/// nom : le format se lit dans les octets, pas dans l'extension. Une
/// jaquette déjà réduite n'est pas décodée (un JPEG est tout de même lu en
/// entier, quelques dizaines de Ko). Une interface ouverte garde l'image
/// d'avant jusqu'à sa fermeture : c'est la même image.
pub(super) fn saved(dir: &Path, files: &[String]) {
    for name in files {
        let path = dir.join(name);
        let wide = decode::file(&path).and_then(|(reader, format)| wide_decoder(reader, format));
        if wide.is_none() {
            continue;
        }
        let Some(mut found) = std::fs::read(&path).ok().and_then(Cover::from_bytes) else {
            continue;
        };
        if self::cover(&mut found)
            && let Err(e) = super::write_atomically(dir, name, &found.bytes)
        {
            report(format!("jaquette {name} : {e}"));
        }
    }
}

/// Le décodeur de l'image si elle est à réduire, après lecture de son seul
/// en-tête : plus large que [`COVER_SAVED_WIDTH`] une fois tournée selon
/// ses EXIF, fixe, et de taille raisonnable.
fn wide_decoder<'a, R: BufRead + Seek + 'a>(
    reader: R,
    format: ImageFormat,
) -> Option<Box<dyn ImageDecoder + 'a>> {
    let mut decoder = decode::decoder(reader, format)?;
    let (width, height) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation().ok()?,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let shown_width = if turned { height } else { width };
    (shown_width > COVER_SAVED_WIDTH).then_some(decoder)
}

/// Décode, tourne comme le fait l'interface (le nouveau fichier ne garde
/// pas les EXIF), réduit et encode.
fn shrunk(
    mut decoder: Box<dyn ImageDecoder + '_>,
    format: ImageFormat,
) -> Option<(Vec<u8>, ImageFormat)> {
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let image = image.resize(COVER_SAVED_WIDTH, u32::MAX, FilterType::Lanczos3);
    // Un canal alpha tout opaque compte pour rien : le WebP sans perte
    // ferait grossir une photo.
    let alpha = image.color().has_alpha() && image.to_rgba8().pixels().any(|p| p.0[3] < u8::MAX);
    let format = match format {
        ImageFormat::WebP if !alpha => ImageFormat::Jpeg,
        other => other,
    };
    let image: DynamicImage = if alpha && format != ImageFormat::Jpeg {
        image.to_rgba8().into()
    } else {
        image.to_rgb8().into()
    };
    let mut out = Vec::new();
    match format {
        ImageFormat::Jpeg => {
            image.write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))
        }
        ImageFormat::Png => image.write_with_encoder(PngEncoder::new(&mut out)),
        ImageFormat::WebP => image.write_with_encoder(WebPEncoder::new_lossless(&mut out)),
    }
    .ok()?;
    Some((out, format))
}

#[cfg(test)]
pub(super) mod tests;
