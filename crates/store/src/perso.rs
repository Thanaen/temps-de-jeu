//! Build perso (fonction `perso`, éteinte dans les builds publics,
//! docs/perso.md) : son dossier dans les données, sa configuration, et la
//! boîte des retours que l'interface remplit et que l'agent vide.

use std::path::{Path, PathBuf};

use crate::{Result, data_dir, data_dir_overridden};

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

/// Le dossier du build perso dans le dossier de données.
pub fn dir() -> Result<PathBuf> {
    Ok(data_dir()?.join(DIR))
}

/// Dépose un retour dans la boîte de `perso` : écrit sous un nom provisoire,
/// puis renommé, pour que l'agent ne lise jamais un retour à moitié écrit.
/// Coupé à [`FEEDBACK_MAX_CHARS`].
pub fn deposit_feedback(perso: &Path, text: &str, now_ms: i64) -> std::io::Result<()> {
    let dir = perso.join(FEEDBACK_DIR);
    std::fs::create_dir_all(&dir)?;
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

#[cfg(test)]
mod tests;
