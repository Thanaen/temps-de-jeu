//! Build perso (fonction `perso`, éteinte dans les builds publics,
//! docs/perso.md) : son dossier dans les données, sa configuration, la
//! copie de la base à envoyer, et la boîte des retours que l'interface
//! remplit et que l'agent vide.

use std::path::{Path, PathBuf};

use crate::{data_dir, data_dir_overridden};

/// Le dépôt privé et son jeton, posés à la main dans le dossier de données.
pub const CONFIG_FILE: &str = "perso.toml";
/// Sous-dossier des données propre au build perso.
const DIR: &str = "perso";
const FEEDBACK_DIR: &str = "retours";
/// Le plus long retour gardé : GitHub refuse une issue de plus de 65 536
/// caractères, et un retour refusé resterait dans la boîte.
pub const FEEDBACK_MAX_CHARS: usize = 60_000;

/// Le dossier de données et le dossier du build perso, si le build perso est
/// installé : `perso.toml` présent, et pas de dossier de données de test.
pub fn installed() -> Option<(PathBuf, PathBuf)> {
    if data_dir_overridden() {
        return None;
    }
    let data = data_dir().ok()?;
    data.join(CONFIG_FILE)
        .exists()
        .then(|| (data.clone(), data.join(DIR)))
}

/// Copie cohérente de la base `database` dans `target`, où un numéro remplace
/// le nom et l'identifiant de chaque ami : les temps servent à juger l'essai,
/// l'identité ne quitte jamais la machine (specs/002-amis-de-jeu, FR-008).
/// Faite par SQLite pendant que l'agent écrit, qui n'attend pas. La copie est
/// récrite ensuite : aucun nom ne reste dans ses pages libres.
pub fn copy_with_anonymous_friends(database: &Path, target: &Path) -> crate::Result<()> {
    let path = target
        .to_str()
        .ok_or_else(|| crate::Error::Io(std::io::Error::other("chemin de la copie illisible")))?;
    crate::ReadStore::open(database)?
        .connection()
        .execute("VACUUM INTO ?1", [path])?;
    let masked = rusqlite::Connection::open(target).and_then(|copy| {
        copy.execute_batch(
            "UPDATE friend SET external_id = 'ami ' || id, name = 'ami ' || id; VACUUM;",
        )
    });
    if masked.is_err() {
        let _ = std::fs::remove_file(target);
    }
    Ok(masked?)
}

/// Le plus d'images jointes à un retour.
pub const FEEDBACK_MAX_IMAGES: usize = 10;
/// La plus grosse image jointe : une capture d'un écran 4K en PNG pèse
/// rarement plus de 10 Mio.
pub const IMAGE_MAX_BYTES: usize = 20 * 1024 * 1024;

const TEXT_FILE: &str = "texte.txt";
/// Posé dans un retour dont les images sont déjà dans le dépôt privé : un
/// nouvel essai ne les renvoie pas.
const IMAGES_SENT_FILE: &str = "images-envoyees";
const DRAFT_EXTENSION: &str = "tmp";

/// Formats d'image qu'une issue GitHub affiche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl ImageKind {
    pub fn extension(self) -> &'static str {
        match self {
            ImageKind::Png => "png",
            ImageKind::Jpeg => "jpg",
            ImageKind::Gif => "gif",
            ImageKind::Webp => "webp",
        }
    }
}

/// Une image jointe à un retour (une capture d'écran).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub kind: ImageKind,
    pub bytes: Vec<u8>,
}

/// Dépose un retour dans la boîte de `perso` : un dossier `<heure>` qui
/// tient le texte et les images (`01.png`, `02.jpg`…), écrit sous un nom
/// provisoire puis renommé d'un coup, pour que l'agent ne lise jamais un
/// retour à moitié écrit. Coupé à [`FEEDBACK_MAX_CHARS`] et
/// [`FEEDBACK_MAX_IMAGES`].
pub fn deposit_feedback(
    perso: &Path,
    text: &str,
    images: &[Image],
    now_ms: i64,
) -> std::io::Result<()> {
    let draft = perso
        .join(FEEDBACK_DIR)
        .join(format!("{now_ms}.{DRAFT_EXTENSION}"));
    std::fs::create_dir_all(&draft)?;
    let written = (|| {
        let text: String = text.chars().take(FEEDBACK_MAX_CHARS).collect();
        std::fs::write(draft.join(TEXT_FILE), text)?;
        for (n, image) in images.iter().take(FEEDBACK_MAX_IMAGES).enumerate() {
            let name = format!("{:02}.{}", n + 1, image.kind.extension());
            std::fs::write(draft.join(name), &image.bytes)?;
        }
        std::fs::rename(&draft, draft.with_extension(""))
    })();
    if written.is_err() {
        let _ = std::fs::remove_dir_all(&draft);
    }
    written
}

/// Un retour complet de la boîte, que l'agent envoie puis retire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    dir: PathBuf,
}

impl Waiting {
    /// Son nom, l'heure du dépôt en millisecondes.
    pub fn name(&self) -> String {
        self.dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn text(&self) -> std::io::Result<String> {
        std::fs::read_to_string(self.dir.join(TEXT_FILE))
    }

    /// Ses images, dans l'ordre où elles ont été jointes.
    pub fn images(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut images: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|n| n != TEXT_FILE && n != IMAGES_SENT_FILE)
            })
            .collect();
        images.sort();
        images
    }

    /// Ses images sont déjà dans le dépôt privé.
    pub fn images_sent(&self) -> bool {
        self.dir.join(IMAGES_SENT_FILE).exists()
    }

    pub fn mark_images_sent(&self) -> std::io::Result<()> {
        std::fs::write(self.dir.join(IMAGES_SENT_FILE), "")
    }

    /// Retire le retour envoyé, texte et images d'un coup.
    pub fn remove(&self) -> std::io::Result<()> {
        std::fs::remove_dir_all(&self.dir)
    }
}

/// Les retours complets de la boîte de `perso`, du plus ancien au plus
/// récent.
pub fn waiting_feedback(perso: &Path) -> Vec<Waiting> {
    let Ok(entries) = std::fs::read_dir(perso.join(FEEDBACK_DIR)) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.extension().is_none())
        .collect();
    dirs.sort();
    dirs.into_iter().map(|dir| Waiting { dir }).collect()
}

#[cfg(test)]
mod tests;
