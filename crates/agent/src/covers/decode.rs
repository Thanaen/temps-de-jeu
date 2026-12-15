//! Décodage borné des jaquettes : l'agent ne décode que des images fixes
//! de taille raisonnable, et vérifie les fichiers WebP avant de les confier
//! au décodeur. Sert à la réduction des jaquettes et à la lecture de leur
//! teinte.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use image::codecs::webp::WebPDecoder;
use image::{ImageDecoder, ImageReader, Limits};
use tdj_net::metadata::{Cover, ImageFormat};

/// Au-delà, ce n'est pas une jaquette : l'image est gardée telle quelle
/// plutôt que décodée par l'agent, dont la mémoire reste petite (SC-006).
/// Les limites du décodeur ne bornent que les côtés : la taille décodée
/// se vérifie à part, avant de décoder.
pub(super) const MAX_SIDE: u32 = 8192;
pub(super) const MAX_DECODED: u64 = 32 * 1024 * 1024;

/// Le fichier de jaquette `path`, ouvert, et son format, lu dans ses
/// premiers octets plutôt que dans son extension.
pub(super) fn file(path: &Path) -> Option<(BufReader<File>, ImageFormat)> {
    let mut reader = BufReader::new(File::open(path).ok()?);
    let format = Cover::from_bytes(reader.fill_buf().ok()?.to_vec())?.format;
    Some((reader, format))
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
pub(super) fn webp_chunks_sound<R: Read + Seek>(reader: &mut R) -> Option<()> {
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
