//! Les fichiers d'icône livrés dans `assets/icons` sont ceux que donne le
//! logo (`tdj_core::logo`). Après un changement du logo, les réécrire :
//! `TDJ_ECRIRE_ICONES=1 cargo test -p tdj-core --test icones`.

use tdj_core::logo::{self, Grid, Render};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons");

enum Contents {
    Png(Render),
    /// Windows : une image par taille, la ressource 1 de l'exécutable.
    Ico(Vec<Render>),
    /// macOS : chaque image avec son type (`icp4` 16 pt, `ic11` 16 pt @2x…).
    Icns(Vec<([u8; 4], Render)>),
    Svg,
}

struct File {
    path: String,
    contents: Contents,
}

/// Tailles de l'icône Windows : petites icônes et barre des tâches de 100
/// à 250 %, grandes icônes de l'Explorateur.
const ICO: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
/// Tailles du thème `hicolor` sous Linux.
const HICOLOR: [u32; 8] = [16, 22, 24, 32, 48, 64, 128, 256];

const fn mac(points: u32, pixels: u32) -> Render {
    Render {
        points,
        pixels,
        grid: Grid::MacOs,
    }
}

fn all() -> Vec<File> {
    let mut files = vec![
        File {
            path: "windows/temps-de-jeu.ico".into(),
            contents: Contents::Ico(ICO.map(Render::full).to_vec()),
        },
        File {
            path: "macos/temps-de-jeu.icns".into(),
            contents: Contents::Icns(vec![
                (*b"icp4", mac(16, 16)),
                (*b"ic11", mac(16, 32)),
                (*b"icp5", mac(32, 32)),
                (*b"ic12", mac(32, 64)),
                (*b"ic07", mac(128, 128)),
                (*b"ic13", mac(128, 256)),
                (*b"ic08", mac(256, 256)),
                (*b"ic14", mac(256, 512)),
                (*b"ic09", mac(512, 512)),
                (*b"ic10", mac(512, 1024)),
            ]),
        },
        File {
            path: "linux/hicolor/scalable/apps/temps-de-jeu.svg".into(),
            contents: Contents::Svg,
        },
    ];
    files.extend(HICOLOR.map(|size| File {
        path: format!("linux/hicolor/{size}x{size}/apps/temps-de-jeu.png"),
        contents: Contents::Png(Render::full(size)),
    }));
    files
}

fn png(render: Render) -> Vec<u8> {
    use image::ImageEncoder as _;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &render.rgba(),
            render.pixels,
            render.pixels,
            image::ExtendedColorType::Rgba8,
        )
        .expect("encodage PNG en mémoire");
    png
}

fn encode(contents: &Contents) -> Vec<u8> {
    match contents {
        Contents::Png(render) => png(*render),
        Contents::Ico(renders) => ico(renders),
        Contents::Icns(renders) => icns(renders),
        Contents::Svg => logo::svg().into_bytes(),
    }
}

/// En-tête, répertoire, puis une image PNG par taille (Windows Vista et
/// après). Une taille de 256 s'écrit 0.
fn ico(renders: &[Render]) -> Vec<u8> {
    let pngs: Vec<Vec<u8>> = renders.iter().map(|render| png(*render)).collect();
    let count = u16::try_from(renders.len()).expect("peu d'images");
    let mut out = [0u16.to_le_bytes(), 1u16.to_le_bytes(), count.to_le_bytes()].concat();
    let mut offset = 6 + 16 * u32::from(count);
    for (render, png) in renders.iter().zip(&pngs) {
        let side = u8::try_from(render.pixels).unwrap_or(0);
        let size = u32::try_from(png.len()).expect("PNG de moins de 4 Go");
        out.extend([side, side, 0, 0]);
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += size;
    }
    pngs.into_iter().for_each(|png| out.extend(png));
    out
}

/// `icns`, longueur totale, puis chaque image : type, longueur, PNG.
fn icns(renders: &[([u8; 4], Render)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, render) in renders {
        let png = png(*render);
        let size = u32::try_from(png.len() + 8).expect("PNG de moins de 4 Go");
        body.extend(kind);
        body.extend(size.to_be_bytes());
        body.extend(png);
    }
    let total = u32::try_from(body.len() + 8).expect("moins de 4 Go");
    [b"icns".to_vec(), total.to_be_bytes().to_vec(), body].concat()
}

/// Ce que montre un fichier, sans dépendre de l'encodeur PNG : les champs
/// d'en-tête et les pixels de chaque image.
#[derive(Debug, PartialEq)]
enum Part {
    Header(Vec<u8>),
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    /// Texte (SVG), aux fins de ligne près.
    Text(String),
}

fn image(png: &[u8]) -> Part {
    let decoded = image::load_from_memory(png)
        .expect("PNG lisible")
        .into_rgba8();
    Part::Image {
        width: decoded.width(),
        height: decoded.height(),
        rgba: decoded.into_raw(),
    }
}

fn decode(bytes: &[u8]) -> Vec<Part> {
    let at = |from: usize, len: usize| &bytes[from..from + len];
    let le = |from: usize| u32::from_le_bytes(at(from, 4).try_into().expect("4 octets"));
    let be = |from: usize| u32::from_be_bytes(at(from, 4).try_into().expect("4 octets"));
    if bytes.starts_with(b"icns") {
        assert_eq!(be(4) as usize, bytes.len(), "longueur totale de l'icns");
        let mut parts = Vec::new();
        let mut from = 8;
        while from < bytes.len() {
            let size = be(from + 4) as usize;
            parts.push(Part::Header(at(from, 4).to_vec()));
            parts.push(image(at(from + 8, size - 8)));
            from += size;
        }
        parts
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
        let mut parts = vec![Part::Header(at(0, 6).to_vec())];
        for entry in (0..count).map(|i| 6 + 16 * i) {
            parts.push(Part::Header(at(entry, 8).to_vec()));
            parts.push(image(at(le(entry + 12) as usize, le(entry + 8) as usize)));
        }
        parts
    } else if bytes.starts_with(b"\x89PNG") {
        vec![image(bytes)]
    } else {
        let text = String::from_utf8(bytes.to_vec()).expect("texte UTF-8");
        vec![Part::Text(text.replace("\r\n", "\n"))]
    }
}

#[test]
fn the_delivered_icons_are_the_logo() {
    let write = std::env::var_os("TDJ_ECRIRE_ICONES").is_some();
    for file in all() {
        let path = std::path::Path::new(ROOT).join(&file.path);
        let expected = encode(&file.contents);
        if write {
            std::fs::create_dir_all(path.parent().expect("dossier")).expect("dossier des icônes");
            std::fs::write(&path, expected).expect("écriture de l'icône");
            continue;
        }
        let delivered = std::fs::read(&path).unwrap_or_else(|e| panic!("{} : {e}", file.path));
        assert!(
            decode(&delivered) == decode(&expected),
            "{} n'est plus le logo : TDJ_ECRIRE_ICONES=1 cargo test -p tdj-core --test icones",
            file.path
        );
    }
}
