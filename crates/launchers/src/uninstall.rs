//! Entrées « Programmes et fonctionnalités » du registre, que Battle.net,
//! l'app EA et Ubisoft Connect remplissent pour leurs jeux (research.md R7).

use std::path::PathBuf;

use crate::installer_path;
use crate::registry::Registry;

const ROOTS: [&str; 3] = [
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

/// Une clé présente sous deux vues du registre n'est rendue qu'une fois,
/// avec la première.
pub fn entries(registry: &dyn Registry) -> Vec<Entry> {
    let mut seen = std::collections::BTreeSet::new();
    ROOTS
        .iter()
        .flat_map(|root| {
            registry.subkeys(root).into_iter().filter_map(move |key| {
                let path = format!(r"{root}\{key}");
                Some(Entry {
                    name: display_name(registry, &path)?,
                    location: registry
                        .string(&path, "InstallLocation")
                        .and_then(|l| installer_path(&l)),
                    publisher: registry.string(&path, "Publisher"),
                    uninstall: registry.string(&path, "UninstallString"),
                    key,
                })
            })
        })
        .filter(|entry| seen.insert(entry.key.to_lowercase()))
        .collect()
}

/// Le nom affiché de l'entrée `key`, cherchée sous chaque vue du registre.
pub fn name_of(registry: &dyn Registry, key: &str) -> Option<String> {
    ROOTS
        .iter()
        .find_map(|root| display_name(registry, &format!(r"{root}\{key}")))
}

fn display_name(registry: &dyn Registry, path: &str) -> Option<String> {
    let name = registry.string(path, "DisplayName")?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}
