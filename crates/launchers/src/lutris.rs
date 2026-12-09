//! Catalogue Lutris (T029, research.md R7), sous Linux : la base SQLite
//! `pga.db` de Lutris, table `games`, lue en lecture seule. Un jeu installé
//! (`installed = 1`) a son dossier (`directory`) ; son exécutable n'est pas
//! dans la base mais dans sa configuration, `games/<configpath>.yml` (clé
//! `exe` de la section `game`), absolu ou relatif au dossier. Le temps déjà
//! joué (`playtime`) est compté en heures.
//!
//! Le dossier d'un jeu Windows est son préfixe Wine, qui peut contenir
//! d'autres jeux (un launcher installé par Lutris, puis ses jeux) : il n'est
//! pas déclaré, seul le dossier de l'exécutable l'est. Un dossier que deux
//! jeux partagent (jeux importés d'un launcher) n'est pas déclaré non plus.
//! Les jeux que Lutris lance par Steam (`runner = 'steam'`) restent à Steam.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::{
    CatalogError, LauncherCatalog, installer_path, is_generic_runner, launcher_executable,
};

/// Une installation de Lutris : sa base, et les dossiers où chercher la
/// configuration des jeux.
#[derive(Debug, Clone)]
pub struct Install {
    pub database: PathBuf,
    pub game_configs: Vec<PathBuf>,
}

/// Lutris, lu depuis une ou plusieurs installations.
#[derive(Debug, Clone)]
pub struct Lutris {
    installs: Vec<Install>,
}

impl Lutris {
    /// Les installations données (tests).
    pub fn new(installs: Vec<Install>) -> Lutris {
        Lutris { installs }
    }

    /// Lutris installé par le système, puis par Flatpak. La configuration
    /// des jeux est dans `~/.config/lutris/games`, ou dans le dossier de
    /// données quand Lutris n'a pas de dossier de configuration.
    pub fn system() -> Lutris {
        let install = |config: Option<PathBuf>, data: Option<PathBuf>| {
            let data = data?.join("lutris");
            Some(Install {
                database: data.join("pga.db"),
                game_configs: config
                    .map(|c| c.join("lutris/games"))
                    .into_iter()
                    .chain([data.join("games")])
                    .collect(),
            })
        };
        let flatpak = dirs::home_dir().map(|h| h.join(".var/app/net.lutris.Lutris"));
        Lutris {
            installs: [
                install(dirs::config_dir(), dirs::data_dir()),
                install(
                    flatpak.as_ref().map(|f| f.join("config")),
                    flatpak.as_ref().map(|f| f.join("data")),
                ),
            ]
            .into_iter()
            .flatten()
            .collect(),
        }
    }

    /// Les jeux de chaque installation qui existe, la première d'abord ; un
    /// jeu (`slug`) déjà vu dans une installation précédente est sauté.
    fn rows(&self) -> Result<Vec<(Row, &Install)>, CatalogError> {
        let existing: Vec<&Install> = self
            .installs
            .iter()
            .filter(|install| install.database.is_file())
            .collect();
        if existing.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        let mut error = None;
        for install in existing {
            match read(&install.database) {
                Ok(rows) => {
                    let slugs: BTreeSet<String> = rows.iter().map(|r| r.slug.clone()).collect();
                    found.extend(
                        rows.into_iter()
                            .filter(|row| !seen.contains(&row.slug))
                            .map(|row| (row, install)),
                    );
                    seen.extend(slugs);
                }
                Err(e) => error = Some(e),
            }
        }
        match error {
            Some(e) if found.is_empty() => Err(e),
            _ if found.is_empty() => Err(CatalogError::NotInstalled),
            _ => Ok(found),
        }
    }
}

impl LauncherCatalog for Lutris {
    fn launcher(&self) -> Launcher {
        Launcher::Lutris
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        let rows = self.rows()?;
        let mut sharing: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for (row, _) in &rows {
            if let Some(dir) = &row.directory {
                *sharing.entry(dir.clone()).or_default() += 1;
            }
        }
        let games: Vec<InstalledGame> = rows
            .into_iter()
            .filter_map(|(row, install)| {
                let shared = row.directory.as_ref().is_some_and(|d| sharing[d] > 1);
                row.game(install, shared)
            })
            .collect();
        if games.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        Ok(games)
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(self
            .rows()?
            .into_iter()
            .filter_map(|(row, _)| {
                let hours = row.playtime.filter(|h| *h > 0.0)?;
                Some(PriorPlaytime {
                    launcher: Launcher::Lutris,
                    total: Duration::try_from_secs_f64(hours * 3600.0).ok()?,
                    external_id: row.slug,
                })
            })
            .collect())
    }
}

/// Un jeu installé de la table `games`.
struct Row {
    slug: String,
    name: String,
    runner: String,
    directory: Option<PathBuf>,
    configpath: Option<String>,
    playtime: Option<f64>,
}

impl Row {
    fn game(self, install: &Install, shared: bool) -> Option<InstalledGame> {
        let executable = self
            .configpath
            .as_deref()
            .and_then(|config| configured_exe(install, config))
            .and_then(|exe| launcher_executable(self.directory.as_deref(), &exe))
            .filter(|exe| !is_generic_runner(exe));
        let install_dir = if self.runner == "wine" {
            executable
                .as_deref()
                .and_then(Path::parent)
                .filter(|parent| {
                    self.directory
                        .as_deref()
                        .is_some_and(|dir| parent.starts_with(dir) && *parent != dir)
                })
                .map(Path::to_path_buf)
        } else {
            self.directory.filter(|_| !shared)
        };
        if install_dir.is_none() && executable.is_none() {
            return None;
        }
        Some(InstalledGame {
            launcher: Launcher::Lutris,
            external_id: self.slug,
            name: self.name,
            install_dirs: install_dir.into_iter().collect(),
            executables: executable.into_iter().collect(),
        })
    }
}

/// `exe` de la section `game` de `games/<config>.yml`, dans le premier
/// dossier de configuration qui a ce fichier.
fn configured_exe(install: &Install, config: &str) -> Option<String> {
    let config = config.trim();
    if config.is_empty() || config.contains(['/', '\\']) {
        return None;
    }
    install.game_configs.iter().find_map(|dir| {
        let text = std::fs::read_to_string(dir.join(format!("{config}.yml"))).ok()?;
        game_exe(&text)
    })
}

/// La valeur de `exe` dans la section `game` d'une configuration de jeu
/// Lutris, telle que l'écrit PyYAML : une clé par ligne, valeur simple ou
/// entre guillemets.
fn game_exe(yaml: &str) -> Option<String> {
    let mut in_game = false;
    for line in yaml.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with([' ', '\t']) {
            in_game = line.trim_end() == "game:";
            continue;
        }
        if in_game && let Some(value) = line.trim_start().strip_prefix("exe:") {
            return Some(unquote(value.trim())).filter(|v| !v.is_empty());
        }
    }
    None
}

fn unquote(value: &str) -> String {
    if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        inner.replace("\\\"", "\"").replace("\\\\", "\\")
    } else {
        value.to_owned()
    }
}

/// `~` en tête de chemin, comme Lutris le développe.
fn expand_home(path: PathBuf) -> PathBuf {
    match (path.strip_prefix("~"), dirs::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path,
    }
}

/// Lecture seule, en attendant au plus une seconde que Lutris finisse
/// d'écrire. Une ligne d'un type inattendu ne cache pas les autres jeux ;
/// une lecture interrompue est une erreur, pas une liste vide.
fn read(db: &Path) -> Result<Vec<Row>, CatalogError> {
    let format = |e: rusqlite::Error| CatalogError::Format {
        path: db.to_owned(),
        message: e.to_string(),
    };
    let connection = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(format)?;
    connection
        .busy_timeout(Duration::from_secs(1))
        .map_err(format)?;
    let mut statement = connection
        .prepare(
            "SELECT COALESCE(NULLIF(TRIM(slug), ''), CAST(id AS TEXT)), name, \
             COALESCE(runner, ''), directory, configpath, playtime FROM games \
             WHERE installed = 1 AND TRIM(COALESCE(name, '')) != '' \
             AND COALESCE(runner, '') != 'steam' ORDER BY id",
        )
        .map_err(format)?;
    let mut rows = statement.query([]).map_err(format)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next().map_err(format)? {
        let parsed = (|| -> rusqlite::Result<Row> {
            Ok(Row {
                slug: row.get(0)?,
                name: row.get::<_, String>(1)?.trim().to_owned(),
                runner: row.get(2)?,
                directory: row
                    .get::<_, Option<String>>(3)?
                    .as_deref()
                    .and_then(installer_path)
                    .map(expand_home),
                configpath: row.get(4)?,
                // Un temps illisible n'empêche pas de reconnaître le jeu.
                playtime: row.get(5).ok().flatten(),
            })
        })();
        found.extend(parsed.ok());
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_of_the_game_section_only() {
        let yaml = "game:\n  args: -windowed\n  exe: 'drive_c/Program Files/L''Archipel/a.exe'\n  prefix: /home/j/Games/a\nsystem:\n  exe: /usr/bin/faux\n";
        assert_eq!(
            game_exe(yaml).as_deref(),
            Some("drive_c/Program Files/L'Archipel/a.exe")
        );
        assert_eq!(game_exe("system:\n  exe: /usr/bin/faux\n"), None);
        assert_eq!(
            game_exe("game:\n  exe: \"/opt/jeu/jeu\"\n").as_deref(),
            Some("/opt/jeu/jeu")
        );
        assert_eq!(game_exe("game:\n  exe: ''\n"), None);
    }
}
