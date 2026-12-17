//! Les fichiers d'icône livrés dans `assets/icons`, tirés du logo
//! (`tdj_core::logo`). Partagé par l'exemple `icones` qui les écrit et par
//! le test qui vérifie qu'ils sont à jour.

use std::path::PathBuf;

use tdj_core::logo::{self, Grid};

/// Une image du logo : affichée sur `points`, rendue sur `pixels`.
#[derive(Debug, Clone, Copy)]
pub struct Image {
    pub points: u32,
    pub pixels: u32,
    pub grid: Grid,
}

impl Image {
    const fn full(size: u32) -> Image {
        Image {
            points: size,
            pixels: size,
            grid: Grid::Full,
        }
    }

    const fn mac(points: u32, pixels: u32) -> Image {
        Image {
            points,
            pixels,
            grid: Grid::MacOs,
        }
    }

    pub fn rgba(self) -> Vec<u8> {
        logo::pixels(self.points, self.pixels, self.grid)
    }

    pub fn png(self) -> Vec<u8> {
        use image::ImageEncoder as _;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &self.rgba(),
                self.pixels,
                self.pixels,
                image::ExtendedColorType::Rgba8,
            )
            .expect("encodage PNG en mémoire");
        png
    }
}

pub enum Contents {
    Png(Image),
    /// Windows : une image par taille, la ressource 1 de l'exécutable.
    Ico(Vec<Image>),
    /// macOS : chaque image avec son type (`icp4` 16 pt, `ic11` 16 pt @2x…).
    Icns(Vec<([u8; 4], Image)>),
    Svg,
}

/// Tailles de l'icône Windows : petites icônes et barre des tâches de 100
/// à 250 %, grandes icônes de l'Explorateur.
const ICO: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
/// Tailles du thème `hicolor` sous Linux.
const HICOLOR: [u32; 8] = [16, 22, 24, 32, 48, 64, 128, 256];

pub fn all() -> Vec<(PathBuf, Contents)> {
    let mut files = vec![
        (
            PathBuf::from("windows/temps-de-jeu.ico"),
            Contents::Ico(ICO.map(Image::full).to_vec()),
        ),
        (
            PathBuf::from("macos/temps-de-jeu.icns"),
            Contents::Icns(vec![
                (*b"icp4", Image::mac(16, 16)),
                (*b"ic11", Image::mac(16, 32)),
                (*b"icp5", Image::mac(32, 32)),
                (*b"ic12", Image::mac(32, 64)),
                (*b"ic07", Image::mac(128, 128)),
                (*b"ic13", Image::mac(128, 256)),
                (*b"ic08", Image::mac(256, 256)),
                (*b"ic14", Image::mac(256, 512)),
                (*b"ic09", Image::mac(512, 512)),
                (*b"ic10", Image::mac(512, 1024)),
            ]),
        ),
        (
            PathBuf::from("linux/hicolor/scalable/apps/temps-de-jeu.svg"),
            Contents::Svg,
        ),
    ];
    for size in HICOLOR {
        files.push((
            PathBuf::from(format!("linux/hicolor/{size}x{size}/apps/temps-de-jeu.png")),
            Contents::Png(Image::full(size)),
        ));
    }
    files
}

impl Contents {
    pub fn images(&self) -> Vec<Image> {
        match self {
            Contents::Png(image) => vec![*image],
            Contents::Ico(images) => images.clone(),
            Contents::Icns(images) => images.iter().map(|(_, image)| *image).collect(),
            Contents::Svg => Vec::new(),
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Contents::Png(image) => image.png(),
            Contents::Ico(images) => ico(images),
            Contents::Icns(images) => icns(images),
            Contents::Svg => logo::svg().into_bytes(),
        }
    }
}

/// En-tête, répertoire, puis une image PNG par taille (Windows Vista et
/// après). Une taille de 256 s'écrit 0.
fn ico(images: &[Image]) -> Vec<u8> {
    let pngs: Vec<Vec<u8>> = images.iter().map(|image| image.png()).collect();
    let count = u16::try_from(images.len()).expect("peu d'images");
    let mut out = [0u16.to_le_bytes(), 1u16.to_le_bytes(), count.to_le_bytes()].concat();
    let mut offset = 6 + 16 * u32::from(count);
    for (image, png) in images.iter().zip(&pngs) {
        let side = u8::try_from(image.pixels).unwrap_or(0);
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
fn icns(images: &[([u8; 4], Image)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, image) in images {
        let png = image.png();
        let size = u32::try_from(png.len() + 8).expect("PNG de moins de 4 Go");
        body.extend(kind);
        body.extend(size.to_be_bytes());
        body.extend(png);
    }
    let total = u32::try_from(body.len() + 8).expect("moins de 4 Go");
    [b"icns".to_vec(), total.to_be_bytes().to_vec(), body].concat()
}

/// Les images PNG d'un fichier, dans l'ordre : pour vérifier un fichier
/// livré sans dépendre de l'encodeur PNG.
pub fn pngs(contents: &Contents, bytes: &[u8]) -> Vec<Vec<u8>> {
    let u32_at = |at: usize, big: bool| {
        let word: [u8; 4] = bytes[at..at + 4].try_into().expect("fichier tronqué");
        if big {
            u32::from_be_bytes(word)
        } else {
            u32::from_le_bytes(word)
        }
    };
    match contents {
        Contents::Png(_) => vec![bytes.to_vec()],
        Contents::Ico(images) => (0..images.len())
            .map(|i| {
                let entry = 6 + 16 * i;
                let (size, offset) = (u32_at(entry + 8, false), u32_at(entry + 12, false));
                bytes[offset as usize..(offset + size) as usize].to_vec()
            })
            .collect(),
        Contents::Icns(_) => {
            let mut at = 8;
            let mut out = Vec::new();
            while at < bytes.len() {
                let size = u32_at(at + 4, true) as usize;
                out.push(bytes[at + 8..at + size].to_vec());
                at += size;
            }
            out
        }
        Contents::Svg => Vec::new(),
    }
}
