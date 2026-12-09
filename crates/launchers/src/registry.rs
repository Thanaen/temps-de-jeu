//! Le registre de Windows, vu par les catalogues (T026) : des clés nommées
//! `HKLM\…` ou `HKCU\…`, leurs sous-clés et leurs valeurs texte. Hors
//! Windows, il est vide. Les tests le remplacent par un export `.reg`.

/// Ce que les catalogues lisent du registre.
pub trait Registry {
    /// Noms des sous-clés de `key` ; vide si la clé n'existe pas.
    fn subkeys(&self, key: &str) -> Vec<String>;
    /// Valeur texte `name` de `key`.
    fn string(&self, key: &str, name: &str) -> Option<String>;
}

/// Le registre de la machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRegistry;

#[cfg(windows)]
impl SystemRegistry {
    fn open(key: &str) -> Option<winreg::RegKey> {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
        let (hive, path) = key.split_once('\\')?;
        let hive = match hive {
            "HKLM" => RegKey::predef(HKEY_LOCAL_MACHINE),
            "HKCU" => RegKey::predef(HKEY_CURRENT_USER),
            _ => return None,
        };
        hive.open_subkey_with_flags(path, KEY_READ).ok()
    }
}

#[cfg(windows)]
impl Registry for SystemRegistry {
    fn subkeys(&self, key: &str) -> Vec<String> {
        SystemRegistry::open(key).map_or_else(Vec::new, |key| {
            key.enum_keys().filter_map(Result::ok).collect()
        })
    }

    fn string(&self, key: &str, name: &str) -> Option<String> {
        SystemRegistry::open(key)?.get_value::<String, _>(name).ok()
    }
}

#[cfg(not(windows))]
impl Registry for SystemRegistry {
    fn subkeys(&self, _key: &str) -> Vec<String> {
        Vec::new()
    }

    fn string(&self, _key: &str, _name: &str) -> Option<String> {
        None
    }
}

/// Un export `.reg` de l'Éditeur du Registre, enregistré en UTF-8 : les
/// valeurs texte seulement. Comme le registre, il ignore la casse des noms.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct RegFile {
    /// Par chemin en minuscules : le chemin tel qu'écrit, et ses valeurs
    /// (nom en minuscules, texte).
    keys: std::collections::BTreeMap<String, (String, Vec<(String, String)>)>,
}

#[cfg(test)]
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
                let value = value
                    .strip_suffix('"')
                    .unwrap_or(value)
                    .replace("\\\\", "\\")
                    .replace("\\\"", "\"");
                if let Some((_, values)) = file.keys.get_mut(key) {
                    values.push((name, value));
                }
            }
        }
        file
    }
}

#[cfg(test)]
impl Registry for RegFile {
    fn subkeys(&self, key: &str) -> Vec<String> {
        let depth = key.split('\\').count();
        let prefix = format!("{}\\", key.to_lowercase());
        let mut names: Vec<String> = self
            .keys
            .iter()
            .filter(|(folded, _)| folded.starts_with(&prefix))
            .filter_map(|(_, (path, _))| path.split('\\').nth(depth).map(str::to_owned))
            .collect();
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        names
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
