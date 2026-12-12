//! Build perso (fonction `perso`, éteinte dans les builds publics,
//! docs/perso.md) : son dossier dans les données, sa configuration, et la
//! boîte des retours que l'interface remplit et que l'agent vide.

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

/// Le plus d'images jointes à un retour.
pub const FEEDBACK_MAX_IMAGES: usize = 10;
/// Formats d'image qu'une issue GitHub affiche, par leur extension.
pub const IMAGE_EXTENSIONS: [&str; 4] = ["png", "jpg", "gif", "webp"];

/// Une image jointe à un retour (une capture d'écran) : ses octets, et
/// l'extension de son format, l'une de [`IMAGE_EXTENSIONS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

/// Dépose un retour dans la boîte de `perso`, avec ses images : les images
/// d'abord (`<heure>-<n>.<extension>`), puis le texte, écrit sous un nom
/// provisoire et renommé, pour que l'agent ne lise jamais un retour à moitié
/// écrit. Coupé à [`FEEDBACK_MAX_CHARS`] et [`FEEDBACK_MAX_IMAGES`].
pub fn deposit_feedback(
    perso: &Path,
    text: &str,
    images: &[Image],
    now_ms: i64,
) -> std::io::Result<()> {
    let dir = perso.join(FEEDBACK_DIR);
    std::fs::create_dir_all(&dir)?;
    for (n, image) in images.iter().take(FEEDBACK_MAX_IMAGES).enumerate() {
        let name = format!("{now_ms}-{}.{}", n + 1, image.extension);
        std::fs::write(dir.join(name), &image.bytes)?;
    }
    let text: String = text.chars().take(FEEDBACK_MAX_CHARS).collect();
    let draft = dir.join(format!("{now_ms}.tmp"));
    std::fs::write(&draft, text)?;
    std::fs::rename(&draft, dir.join(format!("{now_ms}.txt")))
}

/// Les retours complets de la boîte de `perso`, du plus ancien au plus
/// récent.
pub fn waiting_feedback(perso: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(perso.join(FEEDBACK_DIR)) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    paths.sort();
    paths
}

/// Les images jointes au retour `feedback` (un chemin rendu par
/// [`waiting_feedback`]), dans l'ordre où elles ont été jointes.
pub fn attachments(feedback: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (feedback.parent(), feedback.file_stem()) else {
        return Vec::new();
    };
    let prefix = format!("{}-", stem.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut images: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?;
            if !IMAGE_EXTENSIONS.contains(&extension) {
                return None;
            }
            let n = path
                .file_stem()?
                .to_str()?
                .strip_prefix(&prefix)?
                .parse()
                .ok()?;
            Some((n, path))
        })
        .collect();
    images.sort();
    images.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
mod tests;
