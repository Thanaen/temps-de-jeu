//! Doublures pour les tests de ce crate et des autres (fonction `testing`).

use std::collections::BTreeMap;

use crate::registry::Registry;

/// Un export `.reg` de l'Éditeur du Registre, enregistré en UTF-8 : les
/// valeurs texte seulement. Comme le registre, il ignore la casse des noms.
#[derive(Debug, Default)]
pub struct RegFile {
    /// Par chemin en minuscules : le chemin tel qu'écrit, et ses valeurs
    /// (nom en minuscules, texte).
    keys: BTreeMap<String, (String, Vec<(String, String)>)>,
}

impl RegFile {
    pub fn parse(text: &str) -> RegFile {
        let mut file = RegFile::default();
        let mut current = None;
        for line in text.lines().map(str::trim) {
            if let Some(key) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let key = key.replacen("HKEY_LOCAL_MACHINE", "HKLM", 1).replacen(
                    "HKEY_CURRENT_USER",
                    "HKCU",
                    1,
                );
                let folded = key.to_lowercase();
                file.keys
                    .entry(folded.clone())
                    .or_insert_with(|| (key, Vec::new()));
                current = Some(folded);
            } else if let (Some(key), Some((name, value))) = (&current, line.split_once("\"=\"")) {
                let name = name.trim_start_matches('"').to_lowercase();
                let value = unescape(value.strip_suffix('"').unwrap_or(value));
                if let Some((_, values)) = file.keys.get_mut(key) {
                    values.push((name, value));
                }
            }
        }
        file
    }
}

/// `\\` et `\"` d'un texte `.reg`, lus en un seul passage.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => chars.next().unwrap_or('\\'),
            c => c,
        });
    }
    out
}

impl Registry for RegFile {
    fn subkeys(&self, key: &str) -> Vec<String> {
        let depth = key.split('\\').count();
        let prefix = format!("{}\\", key.to_lowercase());
        let names: BTreeMap<String, String> = self
            .keys
            .iter()
            .filter(|(folded, _)| folded.starts_with(&prefix))
            .filter_map(|(_, (path, _))| path.split('\\').nth(depth))
            .map(|name| (name.to_lowercase(), name.to_owned()))
            .collect();
        names.into_values().collect()
    }

    fn string(&self, key: &str, name: &str) -> Option<String> {
        let name = name.to_lowercase();
        self.keys
            .get(&key.to_lowercase())?
            .1
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    }
}
