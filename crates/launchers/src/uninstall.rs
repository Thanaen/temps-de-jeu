//! Entrées « Programmes et fonctionnalités » du registre, que Battle.net,
//! l'app EA et Ubisoft Connect remplissent pour leurs jeux (research.md R7).

use std::path::PathBuf;

use crate::registry::Registry;

const KEYS: [&str; 3] = [
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
];

/// Une entrée qui a au moins un nom.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Nom de la sous-clé.
    pub key: String,
    pub name: String,
    pub location: Option<PathBuf>,
    pub publisher: Option<String>,
    pub uninstall: Option<String>,
}

/// Une clé présente sous deux vues du registre n'est rendue qu'une fois.
pub fn entries(registry: &impl Registry) -> Vec<Entry> {
    let mut seen = std::collections::BTreeSet::new();
    KEYS.iter()
        .flat_map(|root| {
            registry.subkeys(root).into_iter().filter_map(move |key| {
                let path = format!(r"{root}\{key}");
                let name = registry
                    .string(&path, "DisplayName")
                    .filter(|n| !n.trim().is_empty())?;
                Some(Entry {
                    name: name.trim().to_owned(),
                    location: registry
                        .string(&path, "InstallLocation")
                        .and_then(|l| dir(&l)),
                    publisher: registry.string(&path, "Publisher"),
                    uninstall: registry.string(&path, "UninstallString"),
                    key,
                })
            })
        })
        .filter(|entry| seen.insert(entry.key.to_lowercase()))
        .collect()
}

/// Un dossier tel que l'écrivent les installeurs : entre guillemets ou non,
/// avec ou sans séparateur final. Vide, il n'en est pas un.
pub fn dir(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').trim_end_matches(['/', '\\']);
    (!text.is_empty()).then(|| PathBuf::from(text))
}
