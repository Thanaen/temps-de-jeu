//! Jaquettes enregistrées à la largeur où l'interface les montre
//! ([`COVER_SAVED_WIDTH`], docs/perf/jaquettes.md) : l'interface décode
//! chaque image en entier et la garde tant qu'elle tourne.

use std::io::{BufRead, Cursor, Seek};
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::{WebPDecoder, WebPEncoder};
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use tdj_net::metadata::{Cover, ImageFormat};
use tdj_store::COVER_SAVED_WIDTH;

use crate::report;

/// Qualité JPEG de la jaquette réduite : sans perte visible à cette taille.
const JPEG_QUALITY: u8 = 85;

/// Au-delà, ce n'est pas une jaquette : l'image est gardée telle quelle
/// plutôt que décodée par l'agent, dont la mémoire reste petite (SC-006).
const MAX_SIDE: u32 = 8192;
const MAX_ALLOC: u64 = 64 * 1024 * 1024;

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
/// nom : le format se lit dans les octets, pas dans l'extension. Seul
/// l'en-tête d'une jaquette déjà réduite est lu. Une interface ouverte
/// garde l'image d'avant jusqu'à sa fermeture : c'est la même image.
pub(super) fn saved(dir: &Path, files: &[String]) {
    for name in files {
        let path = dir.join(name);
        let wide = std::fs::File::open(&path).ok().and_then(|file| {
            let mut reader = std::io::BufReader::new(file);
            let format = Cover::from_bytes(reader.fill_buf().ok()?.to_vec())?.format;
            wide_decoder(reader, format).map(|_| ())
        });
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
    mut reader: R,
    format: ImageFormat,
) -> Option<Box<dyn ImageDecoder + 'a>> {
    let format = match format {
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::WebP => {
            // Une jaquette animée le reste : réduite, elle serait figée.
            let start = reader.stream_position().ok()?;
            let animated = WebPDecoder::new(&mut reader).ok()?.has_animation();
            reader.seek(std::io::SeekFrom::Start(start)).ok()?;
            if animated {
                return None;
            }
            image::ImageFormat::WebP
        }
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = ImageReader::with_format(reader, format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation().ok()?,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let shown_width = if turned { height } else { width };
    (shown_width > COVER_SAVED_WIDTH).then(|| Box::new(decoder) as Box<dyn ImageDecoder + 'a>)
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
    let alpha = image.color().has_alpha();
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
