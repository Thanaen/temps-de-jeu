use gpui::ImageFormat;
use tdj_store::perso::ImageKind;

use super::on::{attachment, weight};

#[test]
fn a_png_or_a_jpeg_is_kept_as_is() {
    let png = attachment(ImageFormat::Png, vec![1, 2, 3]).unwrap();
    assert_eq!((png.kind, png.bytes), (ImageKind::Png, vec![1, 2, 3]));
    assert_eq!(
        attachment(ImageFormat::Jpeg, vec![4]).unwrap().kind,
        ImageKind::Jpeg
    );
}

#[test]
fn a_bitmap_from_the_clipboard_becomes_a_png() {
    // BMP de 1 × 1 pixel, 24 bits : en-tête de fichier, en-tête DIB, un pixel.
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&58u32.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&1i32.to_le_bytes());
    bmp.extend_from_slice(&1i32.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    bmp.extend_from_slice(&[0x10, 0x20, 0x30, 0]);
    let image = attachment(ImageFormat::Bmp, bmp).unwrap();
    assert_eq!(image.kind, ImageKind::Png);
    assert!(image.bytes.starts_with(b"\x89PNG"));
}

#[test]
fn something_that_is_not_an_image_is_refused() {
    assert!(attachment(ImageFormat::Bmp, b"pas une image".to_vec()).is_err());
}

#[test]
fn a_weight_reads_in_kilobytes_then_megabytes() {
    assert_eq!(weight(1), "1 Ko");
    assert_eq!(weight(245 * 1024), "245 Ko");
    assert_eq!(weight(3 * 1024 * 1024 + 200 * 1024), "3,2 Mo");
}
