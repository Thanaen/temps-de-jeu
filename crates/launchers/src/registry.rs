//! Le registre de Windows, vu par les catalogues (T026) : des clés nommées
//! `HKLM\…` ou `HKCU\…`, leurs sous-clés et leurs valeurs texte. Hors
//! Windows, il est vide. Les tests le remplacent par un export `.reg`
//! (`testing::RegFile`).

use tdj_core::launcher::InstalledGame;
use tdj_core::model::Launcher;

use crate::{CatalogError, LauncherCatalog};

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

/// Un launcher qui inscrit ses jeux dans le registre : il n'est pas
/// installé quand il n'y en inscrit aucun.
#[derive(Debug, Clone, Copy)]
pub struct RegistryCatalog {
    launcher: Launcher,
    games: fn(&dyn Registry) -> Vec<InstalledGame>,
}

impl RegistryCatalog {
    pub(crate) const fn new(
        launcher: Launcher,
        games: fn(&dyn Registry) -> Vec<InstalledGame>,
    ) -> RegistryCatalog {
        RegistryCatalog { launcher, games }
    }
}

impl LauncherCatalog for RegistryCatalog {
    fn launcher(&self) -> Launcher {
        self.launcher
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let games = (self.games)(&SystemRegistry);
        if games.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        Ok(games)
    }
}
