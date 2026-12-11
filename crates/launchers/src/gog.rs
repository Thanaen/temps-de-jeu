//! Catalogue GOG (T027, research.md R7) : GOG Galaxy et les installeurs
//! hors ligne inscrivent chaque jeu sous
//! `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` (`gameName`, `path`,
//! `exe`). Un contenu additionnel y renvoie à son jeu par `dependsOn`. Le
//! temps déjà joué est dans la base de GOG Galaxy,
//! `%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db` (FR-032).

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use tdj_core::launcher::{InstalledGame, PriorPlaytime};
use tdj_core::model::Launcher;

use crate::registry::{Registry, RegistryCatalog};
use crate::{CatalogError, LauncherCatalog, installer_path};

const GAMES: &str = r"HKLM\SOFTWARE\WOW6432Node\GOG.com\Games";

const CATALOG: RegistryCatalog = RegistryCatalog::new(Launcher::Gog, games);

/// GOG : les jeux du registre, et le temps de GOG Galaxy.
pub struct Gog {
    galaxy: Option<PathBuf>,
}

impl Gog {
    /// Avec la base de GOG Galaxy à cet endroit (tests).
    pub fn new(galaxy: PathBuf) -> Gog {
        Gog {
            galaxy: Some(galaxy),
        }
    }

    /// D'après `%ProgramData%`, qui n'existe que sous Windows.
    pub fn system() -> Gog {
        Gog {
            galaxy: std::env::var_os("ProgramData")
                .map(|dir| PathBuf::from(dir).join(r"GOG.com\Galaxy\storage\galaxy-2.0.db")),
        }
    }
}

impl LauncherCatalog for Gog {
    fn launcher(&self) -> Launcher {
        Launcher::Gog
    }

    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError> {
        CATALOG.installed_games()
    }

    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> {
        match &self.galaxy {
            Some(db) if db.is_file() => galaxy_playtime(db),
            _ => Err(CatalogError::NotInstalled),
        }
    }
}

/// Temps des jeux GOG dans la base de GOG Galaxy, tous comptes de la machine
/// réunis. Galaxy y compte aussi les jeux des autres boutiques qu'on lui a
/// reliées (`steam_…`, `epic_…`) : seuls ceux de GOG (`gog_<id>`) sont gardés,
/// les autres viennent de leur propre launcher.
fn galaxy_playtime(db: &Path) -> Result<Vec<PriorPlaytime>, CatalogError> {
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
            "SELECT SUBSTR(releaseKey, 5), SUM(minutesInGame) FROM GameTimes \
             WHERE releaseKey LIKE 'gog\\_%' ESCAPE '\\' GROUP BY releaseKey \
             HAVING SUM(minutesInGame) > 0 ORDER BY releaseKey",
        )
        .map_err(format)?;
    let rows = statement
        .query_map([], |row| {
            Ok(PriorPlaytime {
                launcher: Launcher::Gog,
                external_id: row.get(0)?,
                total: Duration::from_secs(
                    u64::try_from(row.get::<_, i64>(1)?)
                        .unwrap_or(0)
                        .saturating_mul(60),
                ),
            })
        })
        .map_err(format)?;
    rows.collect::<Result<_, _>>().map_err(format)
}

/// Les jeux que GOG a inscrits dans `registry`, sans leurs contenus
/// additionnels.
pub fn games(registry: &dyn Registry) -> Vec<InstalledGame> {
    registry
        .subkeys(GAMES)
        .into_iter()
        .filter_map(|key| {
            let path = format!(r"{GAMES}\{key}");
            let value = |name| {
                registry
                    .string(&path, name)
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty())
            };
            if value("dependsOn").is_some() {
                return None;
            }
            Some(InstalledGame {
                launcher: Launcher::Gog,
                name: value("gameName")?,
                install_dirs: vec![value("path").and_then(|p| installer_path(&p))?],
                executables: value("exe")
                    .and_then(|e| installer_path(&e))
                    .into_iter()
                    .collect(),
                external_id: value("gameID").unwrap_or(key),
            })
        })
        .collect()
}
