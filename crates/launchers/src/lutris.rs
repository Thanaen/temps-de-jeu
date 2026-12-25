//! Catalogue Lutris (T029, research.md R7), sous Linux : la base SQLite
//! `pga.db` de Lutris, table `games`, lue en lecture seule. Un jeu installé
//! (`installed = 1`) a son dossier (`directory`) ; son exécutable n'est pas
//! dans la base mais dans sa configuration, `games/<configpath>.yml` (clé
//! `exe` de la section `game`), absolu ou relatif au dossier. Le temps déjà
//! joué (`playtime`) est compté en heures.
//!
//! Un jeu Windows ne déclare que son exécutable : son dossier est un préfixe
//! Wine, que partagent un launcher installé par Lutris et ses jeux, et le
//! dossier du launcher contient souvent ces jeux (Ubisoft Connect, Steam
//! pour Windows). Un exécutable ou un dossier que deux jeux déclarent (les
//! jeux importés d'un launcher reprennent sa configuration) n'est à aucun.
//! Les jeux que Lutris lance par Steam (`runner = 'steam'`) restent à Steam.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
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

    /// La jaquette que Lutris a déjà téléchargée pour le jeu `slug` : son
    /// dossier `coverart`, à côté de la base, la nomme `<slug>.jpg` (ou
    /// `.png`). Rien pour un identifiant qui sortirait de ce dossier.
    pub fn cover(&self, slug: &str) -> Option<PathBuf> {
        if slug.is_empty() || slug.starts_with('.') || slug.contains(['/', '\\']) {
            return None;
        }
        self.installs.iter().find_map(|install| {
            let dir = install.database.with_file_name("coverart");
            ["jpg", "png"]
                .into_iter()
                .map(|ext| dir.join(format!("{slug}.{ext}")))
                .find(|path| path.is_file())
        })
    }

    /// Les jeux de chaque installation qui existe, la première d'abord ; un
    /// jeu (`slug`) déjà vu dans une installation précédente est sauté.
    /// Avec eux, l'erreur d'une installation illisible quand une autre a
    /// des jeux.
    fn rows(&self) -> Result<Rows<'_>, CatalogError> {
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
            unread => Ok(Rows { found, unread }),
        }
    }
}

impl LauncherCatalog for Lutris {
    fn launcher(&self) -> Launcher {
        Launcher::Lutris
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        // Une installation illisible ne cache pas les jeux de l'autre.
        let rows = self.rows()?;
        let mut games: Vec<InstalledGame> = rows
            .found
            .into_iter()
            .map(|(row, install)| row.game(install))
            .collect();
        let shared = |paths: Vec<&PathBuf>| {
            let mut count: BTreeMap<&PathBuf, usize> = BTreeMap::new();
            for path in paths {
                *count.entry(path).or_default() += 1;
            }
            count
                .into_iter()
                .filter(|(_, n)| *n > 1)
                .map(|(path, _)| path.clone())
                .collect::<BTreeSet<PathBuf>>()
        };
        let shared_exes = shared(games.iter().flat_map(|g| &g.executables).collect());
        let shared_dirs = shared(games.iter().flat_map(|g| &g.install_dirs).collect());
        for game in &mut games {
            game.executables.retain(|exe| !shared_exes.contains(exe));
            game.install_dirs.retain(|dir| !shared_dirs.contains(dir));
        }
        games.retain(|g| !g.executables.is_empty() || !g.install_dirs.is_empty());
        if games.is_empty() {
            return Err(rows.unread.unwrap_or(CatalogError::NotInstalled));
        }
        Ok(games)
    }

    /// L'import n'a lieu qu'une fois : une installation illisible le fait
    /// attendre, plutôt que d'y perdre son temps.
    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        let rows = self.rows()?;
        if let Some(unread) = rows.unread {
            return Err(unread);
        }
        Ok(rows
            .found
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

struct Rows<'a> {
    found: Vec<(Row, &'a Install)>,
    unread: Option<CatalogError>,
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
    fn game(self, install: &Install) -> InstalledGame {
        let executable = self
            .configpath
            .as_deref()
            .and_then(|config| configured_exe(install, config))
            .and_then(|exe| {
                let exe = expand_home(PathBuf::from(exe.trim()));
                launcher_executable(self.directory.as_deref(), &exe.to_string_lossy())
            })
            .filter(|exe| !is_generic_runner(exe));
        let install_dir = self.directory.filter(|_| self.runner != "wine");
        InstalledGame {
            launcher: Launcher::Lutris,
            external_id: self.slug,
            name: self.name,
            install_dirs: install_dir.into_iter().collect(),
            executables: executable.into_iter().collect(),
        }
    }
}

#[derive(Deserialize)]
struct GameConfig {
    game: Option<GameSection>,
}

#[derive(Deserialize)]
struct GameSection {
    exe: Option<String>,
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
        let config: GameConfig = serde_norway::from_str(&text).ok()?;
        config.game?.exe.filter(|exe| !exe.trim().is_empty())
    })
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
