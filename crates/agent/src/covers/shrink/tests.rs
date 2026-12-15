use image::{ImageBuffer, ImageEncoder, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;
use crate::covers::decode::{MAX_SIDE, webp_chunks_sound};

mod bench;

/// Une image aux couleurs variées, que les encodeurs ne réduisent pas à rien.
fn picture(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let n = x
            .wrapping_mul(2_654_435_761)
            .wrapping_add(y.wrapping_mul(40_503));
        Rgb([
            (x * 255 / width) as u8,
            (y * 255 / height) as u8,
            (n >> 24) as u8,
        ])
    })
}

/// Une jaquette JPEG de `width` × `height`.
pub(in crate::covers) fn jpeg(width: u32, height: u32) -> Cover {
    let mut bytes = Vec::new();
    picture(width, height)
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
        .unwrap();
    Cover {
        bytes,
        format: ImageFormat::Jpeg,
    }
}

fn encoded(image: DynamicImage, format: ImageFormat) -> Cover {
    let mut bytes = Vec::new();
    match format {
        ImageFormat::Jpeg => unreachable!("voir jpeg()"),
        ImageFormat::Png => image.write_with_encoder(PngEncoder::new(&mut bytes)),
        ImageFormat::WebP => image.write_with_encoder(WebPEncoder::new_lossless(&mut bytes)),
    }
    .unwrap();
    Cover { bytes, format }
}

fn dimensions(bytes: &[u8]) -> (u32, u32) {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .unwrap()
        .into_dimensions()
        .unwrap()
}

/// Mémoire que l'interface prend pour l'image décodée : 4 octets par pixel
/// (GPUI la garde en BGRA, à sa taille).
fn decoded_bytes(bytes: &[u8]) -> u64 {
    let (width, height) = dimensions(bytes);
    u64::from(width) * u64::from(height) * 4
}

fn sniffed(bytes: &[u8]) -> Option<ImageFormat> {
    Cover::from_bytes(bytes.to_vec()).map(|cover| cover.format)
}

#[test]
fn a_shop_cover_is_shrunk_to_the_saved_width_in_its_format() {
    let original = jpeg(600, 900);
    let mut shrunk = original.clone();
    assert!(cover(&mut shrunk));
    assert_eq!(dimensions(&shrunk.bytes), (COVER_SAVED_WIDTH, 288));
    assert_eq!(shrunk.format, ImageFormat::Jpeg);
    assert_eq!(sniffed(&shrunk.bytes), Some(ImageFormat::Jpeg));
    // Garde-fou par comptage : l'interface décode neuf fois moins d'octets.
    assert!(decoded_bytes(&original.bytes) >= 9 * decoded_bytes(&shrunk.bytes));
    assert!(shrunk.bytes.len() * 3 < original.bytes.len());
}

#[test]
fn an_opaque_png_stays_a_png_and_transparency_is_kept() {
    let mut opaque = encoded(picture(400, 600).into(), ImageFormat::Png);
    assert!(cover(&mut opaque));
    assert_eq!(sniffed(&opaque.bytes), Some(ImageFormat::Png));
    assert_eq!(dimensions(&opaque.bytes), (COVER_SAVED_WIDTH, 288));

    let image = RgbaImage::from_fn(400, 600, |x, _| Rgba([200, 30, 30, (x % 256) as u8]));
    let mut clear = Cover {
        bytes: Vec::new(),
        format: ImageFormat::Png,
    };
    PngEncoder::new(&mut clear.bytes)
        .write_image(image.as_raw(), 400, 600, image::ExtendedColorType::Rgba8)
        .unwrap();
    assert!(cover(&mut clear));
    let decoded = image::load_from_memory(&clear.bytes).unwrap();
    assert_eq!(
        (decoded.width(), decoded.height()),
        (COVER_SAVED_WIDTH, 288)
    );
    assert!(decoded.color().has_alpha());
}

/// L'encodeur WebP sans perte ferait grossir une jaquette WebP opaque : elle
/// devient un JPEG. Avec de la transparence, elle reste en WebP.
#[test]
fn an_opaque_webp_becomes_a_jpeg_and_a_transparent_one_stays_webp() {
    let mut opaque = encoded(picture(400, 600).into(), ImageFormat::WebP);
    assert!(cover(&mut opaque));
    assert_eq!(opaque.format, ImageFormat::Jpeg);
    assert_eq!(sniffed(&opaque.bytes), Some(ImageFormat::Jpeg));

    let image = RgbaImage::from_fn(400, 600, |x, y| {
        Rgba([x as u8, y as u8, 0, (x % 256) as u8])
    });
    let mut clear = encoded(image.into(), ImageFormat::WebP);
    assert!(cover(&mut clear));
    assert_eq!(clear.format, ImageFormat::WebP);
    assert_eq!(dimensions(&clear.bytes), (COVER_SAVED_WIDTH, 288));

    // Un canal alpha où tout est opaque ne compte pas comme transparence.
    let image = DynamicImage::from(picture(400, 600)).to_rgba8();
    let mut opaque_alpha = encoded(image.into(), ImageFormat::WebP);
    assert!(cover(&mut opaque_alpha));
    assert_eq!(opaque_alpha.format, ImageFormat::Jpeg);
}

/// `webp` (fichier simple, « RIFF », taille, « WEBP », un bloc) suivi de
/// `chunk`, qui annonce `declared` octets ; la taille RIFF est recalculée.
fn webp_with(webp: &[u8], first: Option<&[u8]>, chunk: &[u8; 4], declared: u32) -> Vec<u8> {
    let mut body = b"WEBP".to_vec();
    body.extend_from_slice(first.unwrap_or_default());
    body.extend_from_slice(&webp[12..]);
    body.extend_from_slice(chunk);
    body.extend_from_slice(&declared.to_le_bytes());
    body.extend_from_slice(b"II*\0");
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(body.len() as u32).to_le_bytes());
    file.extend_from_slice(&body);
    file
}

/// Le décodeur WebP réserve la taille qu'un bloc annonce avant de le lire :
/// un bloc qui dépasse la fin du fichier le fait refuser avant tout décodage.
#[test]
fn a_webp_whose_chunk_runs_past_the_end_is_kept_as_it_is() {
    let webp = encoded(picture(400, 600).into(), ImageFormat::WebP).bytes;
    assert_eq!(&webp[12..16], b"VP8L");
    // Un bloc inconnu que le décodeur ne lirait pas : l'image se décoderait.
    let junk = webp_with(&webp, None, b"JUNK", 1000);
    // Un bloc EXIF de 4 Gio annoncés, lu pour l'orientation avant la
    // largeur : sans la vérification, l'agent réservait 4 Gio.
    let mut vp8x = b"VP8X".to_vec();
    vp8x.extend_from_slice(&10u32.to_le_bytes());
    vp8x.extend_from_slice(&[0x08, 0, 0, 0]);
    vp8x.extend_from_slice(&399u32.to_le_bytes()[..3]);
    vp8x.extend_from_slice(&599u32.to_le_bytes()[..3]);
    let exif = webp_with(&webp, Some(&vp8x), b"EXIF", 0xFFFF_FFF0);
    // Sans le refus, la réservation de 4 Gio réussirait souvent à vide
    // (mémoire virtuelle) et le décodage échouerait ensuite : seul le refus
    // se voit.
    assert_eq!(webp_chunks_sound(&mut Cursor::new(&exif)), None);
    for bytes in [junk, exif] {
        let original = Cover {
            bytes,
            format: ImageFormat::WebP,
        };
        let mut kept = original.clone();
        assert!(!cover(&mut kept));
        assert_eq!(kept, original);
    }
}

/// Une image `VP8 ` plus grande que le canevas `VP8X` serait décodée en
/// entier avant d'être refusée : elle est refusée sur ses en-têtes.
#[test]
fn a_webp_frame_larger_than_its_canvas_is_refused_on_its_headers() {
    let vp8x = |width: u32, height: u32| {
        let mut chunk = b"VP8X".to_vec();
        chunk.extend_from_slice(&10u32.to_le_bytes());
        chunk.extend_from_slice(&[0; 4]);
        chunk.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
        chunk.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
        chunk
    };
    // En-tête d'image clé VP8 : étiquette, code de départ, côtés.
    let mut frame = vec![0x10, 0x02, 0x00, 0x9D, 0x01, 0x2A];
    frame.extend_from_slice(&14_000u16.to_le_bytes());
    frame.extend_from_slice(&14_000u16.to_le_bytes());
    let file = |canvas: Vec<u8>| {
        let mut body = b"WEBP".to_vec();
        body.extend_from_slice(&canvas);
        body.extend_from_slice(b"VP8 ");
        body.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        body.extend_from_slice(&frame);
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend_from_slice(&body);
        file
    };
    assert_eq!(
        webp_chunks_sound(&mut Cursor::new(file(vp8x(400, 600)))),
        None
    );
    assert_eq!(
        webp_chunks_sound(&mut Cursor::new(file(vp8x(14_000, 14_000)))),
        Some(())
    );
}

#[test]
fn a_narrow_huge_or_unreadable_cover_is_kept_as_it_is() {
    for original in [
        jpeg(COVER_SAVED_WIDTH, 288),
        jpeg(120, 180),
        // Plus large que ce que l'agent accepte de décoder.
        encoded(RgbImage::new(MAX_SIDE + 1, 2).into(), ImageFormat::Png),
        // Petit fichier, mais plus lourd une fois décodé (8 octets par pixel).
        encoded(
            DynamicImage::ImageRgba16(ImageBuffer::new(2100, 2100)),
            ImageFormat::Png,
        ),
        Cover {
            bytes: vec![0xFF, 0xD8, 0xFF, 0xE0],
            format: ImageFormat::Jpeg,
        },
    ] {
        let mut kept = original.clone();
        assert!(!cover(&mut kept));
        assert_eq!(kept, original);
    }
}

#[test]
fn covers_saved_by_an_older_version_are_shrunk_once() {
    let dir = tempfile::tempdir().unwrap();
    let opaque_webp = encoded(picture(400, 600).into(), ImageFormat::WebP);
    std::fs::write(dir.path().join("1-10.jpg"), jpeg(600, 900).bytes).unwrap();
    std::fs::write(dir.path().join("2-10.jpg"), jpeg(150, 225).bytes).unwrap();
    std::fs::write(dir.path().join("3-10.webp"), &opaque_webp.bytes).unwrap();
    let files = ["1-10.jpg", "2-10.jpg", "3-10.webp", "absente.jpg"].map(String::from);
    saved(dir.path(), &files);
    let read = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
    assert_eq!(dimensions(&read("1-10.jpg")), (COVER_SAVED_WIDTH, 288));
    assert_eq!(dimensions(&read("2-10.jpg")), (150, 225));
    // Sous le même nom : le format se lit dans les octets.
    assert_eq!(sniffed(&read("3-10.webp")), Some(ImageFormat::Jpeg));
    // Déjà réduites : rien n'est réécrit au démarrage suivant.
    let before = std::fs::metadata(dir.path().join("1-10.jpg"))
        .unwrap()
        .modified()
        .unwrap();
    saved(dir.path(), &files);
    let after = std::fs::metadata(dir.path().join("1-10.jpg"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(before, after);
}
