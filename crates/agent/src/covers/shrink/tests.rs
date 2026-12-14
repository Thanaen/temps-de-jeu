use std::time::{Duration, Instant};

use image::{ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;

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

fn jpeg(width: u32, height: u32) -> Cover {
    let mut bytes = Vec::new();
    picture(width, height)
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
        .unwrap();
    Cover {
        bytes,
        format: ImageFormat::Jpeg,
    }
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

#[test]
fn a_shop_cover_is_shrunk_to_the_kept_width_in_its_format() {
    let cover = jpeg(600, 900);
    let shrunk = shrink(&cover).expect("600 px : à réduire");
    assert_eq!(dimensions(&shrunk), (WIDTH, 288));
    assert_eq!(
        Cover::from_bytes(shrunk.clone()).map(|c| c.format),
        Some(ImageFormat::Jpeg)
    );
    // Garde-fou par comptage : l'interface décode neuf fois moins d'octets.
    assert!(decoded_bytes(&cover.bytes) >= 9 * decoded_bytes(&shrunk));
    assert!(shrunk.len() * 3 < cover.bytes.len());
}

#[test]
fn a_cover_with_transparency_keeps_it() {
    let image = RgbaImage::from_fn(400, 600, |x, _| Rgba([200, 30, 30, (x % 256) as u8]));
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(image.as_raw(), 400, 600, image::ExtendedColorType::Rgba8)
        .unwrap();
    let shrunk = shrink(&Cover {
        bytes,
        format: ImageFormat::Png,
    })
    .unwrap();
    let decoded = image::load_from_memory(&shrunk).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (WIDTH, 288));
    assert!(decoded.color().has_alpha());
}

#[test]
fn a_small_or_unreadable_cover_is_kept_as_it_is() {
    assert_eq!(shrink(&jpeg(WIDTH, 288)), None);
    assert_eq!(shrink(&jpeg(120, 180)), None);
    let broken = Cover {
        bytes: vec![0xFF, 0xD8, 0xFF, 0xE0],
        format: ImageFormat::Jpeg,
    };
    assert_eq!(shrink(&broken), None);
}

#[test]
fn covers_saved_by_an_older_version_are_shrunk_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("1-10.jpg"), jpeg(600, 900).bytes).unwrap();
    std::fs::write(dir.path().join("2-10.jpg"), jpeg(150, 225).bytes).unwrap();
    let files = [
        "1-10.jpg".to_owned(),
        "2-10.jpg".to_owned(),
        "absente.jpg".to_owned(),
    ];
    assert_eq!(shrink_saved(dir.path(), &files), 1);
    let read = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
    assert_eq!(dimensions(&read("1-10.jpg")), (WIDTH, 288));
    assert_eq!(dimensions(&read("2-10.jpg")), (150, 225));
    // Déjà réduites : rien à refaire au démarrage suivant.
    assert_eq!(shrink_saved(dir.path(), &files), 0);
}

/// Banc (docs/perf/jaquettes.md) : `TDJ_BENCH_COVERS=<dossier d'images>
/// cargo test --release -p tdj-agent bench_covers -- --ignored --nocapture`.
#[test]
#[ignore = "banc, lancé à la main"]
fn bench_covers() {
    let dir = std::env::var("TDJ_BENCH_COVERS").expect("TDJ_BENCH_COVERS : dossier d'images");
    let mut covers: Vec<(String, Cover)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|entry| {
            let cover = Cover::from_bytes(std::fs::read(entry.path()).ok()?)?;
            Some((entry.file_name().to_string_lossy().into_owned(), cover))
        })
        .collect();
    covers.sort_by(|a, b| a.0.cmp(&b.0));
    // Le décodage de l'interface : l'image entière, en RGBA.
    let decode = |bytes: &[u8]| {
        let start = Instant::now();
        let image = image::load_from_memory(bytes).unwrap().into_rgba8();
        (start.elapsed(), image.len() as u64)
    };
    let median = |mut runs: Vec<Duration>| {
        runs.sort();
        runs[runs.len() / 2]
    };
    let (mut disk, mut ram, mut disk_after, mut ram_after) = (0, 0, 0, 0);
    let (mut decode_before, mut decode_after, mut shrinking) =
        (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    for (name, cover) in &covers {
        let shrunk = shrink(cover).unwrap_or_else(|| cover.bytes.clone());
        let before = median((0..5).map(|_| decode(&cover.bytes).0).collect());
        let after = median((0..5).map(|_| decode(&shrunk).0).collect());
        let cost = median(
            (0..5)
                .map(|_| {
                    let start = Instant::now();
                    shrink(cover);
                    start.elapsed()
                })
                .collect(),
        );
        let (ram_one, ram_one_after) = (decode(&cover.bytes).1, decode(&shrunk).1);
        println!(
            "{name:28} {:>8} → {:>7} o   {:>8} → {:>7} o décodés   décodage {:>6.2} → {:>5.2} ms   réduction {:>6.2} ms",
            cover.bytes.len(),
            shrunk.len(),
            ram_one,
            ram_one_after,
            before.as_secs_f64() * 1e3,
            after.as_secs_f64() * 1e3,
            cost.as_secs_f64() * 1e3,
        );
        disk += cover.bytes.len() as u64;
        disk_after += shrunk.len() as u64;
        ram += ram_one;
        ram_after += ram_one_after;
        decode_before += before;
        decode_after += after;
        shrinking += cost;
    }
    let ratio = |a: u64, b: u64| a as f64 / b as f64;
    println!(
        "{} jaquettes : disque {disk} → {disk_after} o (×{:.1}), décodées {ram} → {ram_after} o (×{:.1}), décodage {:.1} → {:.1} ms (×{:.1}), réduction une fois {:.1} ms",
        covers.len(),
        ratio(disk, disk_after),
        ratio(ram, ram_after),
        decode_before.as_secs_f64() * 1e3,
        decode_after.as_secs_f64() * 1e3,
        decode_before.as_secs_f64() / decode_after.as_secs_f64(),
        shrinking.as_secs_f64() * 1e3,
    );
}
