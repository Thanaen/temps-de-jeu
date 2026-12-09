//! Catalogue Lutris (T029, research.md R7), sous Linux : la base SQLite
//! `pga.db` de Lutris, table `games`. Un jeu installé (`installed = 1`) a
//! son dossier (`directory`, le préfixe Wine pour un jeu Windows) et son
//! exécutable (`executable`, absolu ou relatif au dossier). Le temps déjà
//! joué (`playtime`) y est compté en heures.
//!
//! Les jeux que Lutris lance par Steam (`runner = 'steam'`) restent à
//! Steam : ils sont écartés.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::{CatalogError, LauncherCatalog};

/// Lutris, lu depuis une ou plusieurs bases.
#[derive(Debug, Clone)]
pub struct Lutris {
    databases: Vec<PathBuf>,
}

impl Lutris {
    /// Les bases données (tests).
    pub fn new(databases: Vec<PathBuf>) -> Lutris {
        Lutris { databases }
    }

    /// Sous Linux, la base de Lutris installé par le système puis par
    /// Flatpak ; ailleurs, aucune.
    pub fn system() -> Lutris {
        let mut databases = Vec::new();
        if cfg!(all(unix, not(target_os = "macos"))) {
            databases.extend(dirs::data_dir().map(|d| d.join("lutris/pga.db")));
            databases.extend(
                dirs::home_dir().map(|h| h.join(".var/app/net.lutris.Lutris/data/lutris/pga.db")),
            );
        }
        Lutris { databases }
    }

    /// Les lignes de chaque base qui existe, la première d'abord ; un même
    /// jeu (même `slug`) n'est rendu qu'une fois.
    fn rows(&self) -> Result<Vec<Row>, CatalogError> {
        let existing: Vec<&PathBuf> = self.databases.iter().filter(|db| db.is_file()).collect();
        if existing.is_empty() {
            return Err(CatalogError::NotInstalled);
        }
        let mut rows: Vec<Row> = Vec::new();
        let mut error = None;
        for db in existing {
            match read(db) {
                Ok(found) => {
                    for row in found {
                        if !rows.iter().any(|r| r.slug == row.slug) {
                            rows.push(row);
                        }
                    }
                }
                Err(e) => error = Some(e),
            }
        }
        match error {
            Some(e) if rows.is_empty() => Err(e),
            _ => Ok(rows),
        }
    }
}

impl LauncherCatalog for Lutris {
    fn launcher(&self) -> Launcher {
        Launcher::Lutris
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        Ok(self.rows()?.into_iter().filter_map(Row::game).collect())
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        Ok(self
            .rows()?
            .into_iter()
            .filter_map(|row| {
                let hours = row.playtime.filter(|h| *h > 0.0)?;
                Some(PriorPlaytime {
                    launcher: Launcher::Lutris,
                    total: Duration::try_from_secs_f64(hours * 3600.0).unwrap_or(Duration::MAX),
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
    directory: Option<String>,
    executable: Option<String>,
    playtime: Option<f64>,
}

impl Row {
    fn game(self) -> Option<InstalledGame> {
        let directory = self
            .directory
            .map(|d| d.trim().trim_end_matches('/').to_owned())
            .filter(|d| !d.is_empty())
            .map(PathBuf::from);
        let executable = self
            .executable
            .map(|e| e.trim().to_owned())
            .filter(|e| !e.is_empty())
            .map(|e| match &directory {
                Some(dir) if Path::new(&e).is_relative() => dir.join(e),
                _ => PathBuf::from(e),
            });
        if directory.is_none() && executable.is_none() {
            return None;
        }
        Some(InstalledGame {
            launcher: Launcher::Lutris,
            external_id: self.slug,
            name: self.name,
            install_dirs: directory.into_iter().collect(),
            executables: executable.into_iter().collect(),
        })
    }
}

/// Lecture seule : Lutris peut écrire dans sa base pendant ce temps.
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
    let mut statement = connection
        .prepare(
            "SELECT COALESCE(NULLIF(TRIM(slug), ''), CAST(id AS TEXT)), name, directory, \
             executable, playtime FROM games \
             WHERE installed = 1 AND TRIM(COALESCE(name, '')) != '' \
             AND COALESCE(runner, '') != 'steam' ORDER BY id",
        )
        .map_err(format)?;
    let rows = statement
        .query_map([], |row| {
            Ok(Row {
                slug: row.get(0)?,
                name: row.get::<_, String>(1)?.trim().to_owned(),
                directory: row.get(2)?,
                executable: row.get(3)?,
                // Un temps illisible n'empêche pas de reconnaître le jeu.
                playtime: row.get(4).ok().flatten(),
            })
        })
        .map_err(format)?;
    // Une ligne d'un type inattendu ne cache pas les autres jeux.
    Ok(rows.filter_map(Result::ok).collect())
}
