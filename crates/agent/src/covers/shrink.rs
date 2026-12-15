//! Jaquettes enregistrées à la largeur où l'interface les montre
//! ([`COVER_SAVED_WIDTH`], docs/perf/jaquettes.md) : l'interface décode
//! chaque image en entier et la garde tant qu'elle tourne.

use std::io::{BufRead, Cursor, Read, Seek, SeekFrom};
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
/// Les limites du décodeur ne bornent que les côtés : la taille décodée
/// se vérifie à part, avant de décoder.
const MAX_SIDE: u32 = 8192;
const MAX_DECODED: u64 = 32 * 1024 * 1024;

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
    reader: R,
    format: ImageFormat,
) -> Option<Box<dyn ImageDecoder + 'a>> {
    let mut decoder = decoder(reader, format)?;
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

/// Le décodeur de l'image, après lecture de son seul en-tête, si elle est
/// fixe et de taille raisonnable.
pub(super) fn decoder<'a, R: BufRead + Seek + 'a>(
    mut reader: R,
    format: ImageFormat,
) -> Option<Box<dyn ImageDecoder + 'a>> {
    let format = match format {
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::WebP => {
            webp_chunks_sound(&mut reader)?;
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
    limits.max_alloc = Some(MAX_DECODED);
    let mut reader = ImageReader::with_format(reader, format);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    (decoder.total_bytes() <= MAX_DECODED).then(|| Box::new(decoder) as Box<dyn ImageDecoder + 'a>)
}

/// Vérifie les blocs du fichier WebP avant de le confier au décodeur, qui
/// réserve la mémoire sur la foi de tailles qu'il ne compare à rien :
/// - chaque bloc tient dans le fichier (sinon 4 Gio pour un bloc EXIF
///   mensonger de 68 octets) ;
/// - l'image `VP8 ` a la taille du canevas `VP8X`, celle que
///   `total_bytes` donne (sinon une image de 16 383 px de côté se décode
///   en entier avant d'être refusée). Le décodeur refuse de toute façon un
///   fichier où elles diffèrent.
fn webp_chunks_sound<R: Read + Seek>(reader: &mut R) -> Option<()> {
    let start = reader.stream_position().ok()?;
    let end = reader.seek(SeekFrom::End(0)).ok()?;
    let mut canvas = None;
    // « RIFF », taille, « WEBP », puis les blocs : nom, taille, données
    // complétées à un nombre pair d'octets.
    let mut at = start + 12;
    while at + 8 <= end {
        reader.seek(SeekFrom::Start(at)).ok()?;
        // Nom, taille et les 10 premiers octets de données.
        let mut header = Vec::with_capacity(18);
        reader.by_ref().take(18).read_to_end(&mut header).ok()?;
        let le = |bytes: &[u8]| bytes.iter().rev().fold(0u32, |n, &b| n << 8 | u32::from(b));
        let size = u64::from(le(&header[4..8]));
        let data_end = at + 8 + size;
        if data_end > end {
            return None;
        }
        let data = &header[8..];
        match &header[..4] {
            b"VP8X" if data.len() >= 10 => {
                canvas = Some((le(&data[4..7]) + 1, le(&data[7..10]) + 1));
            }
            b"VP8 " if canvas.is_some() => {
                let frame = (data.len() >= 10)
                    .then(|| (le(&data[6..8]) & 0x3FFF, le(&data[8..10]) & 0x3FFF));
                if frame != canvas {
                    return None;
                }
            }
            _ => {}
        }
        at = data_end + size % 2;
    }
    reader.seek(SeekFrom::Start(start)).ok()?;
    Some(())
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
