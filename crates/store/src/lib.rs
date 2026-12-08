//! Stockage local de Temps de Jeu (research.md R3, data-model.md).
//!
//! Un seul écrivain, l'agent, par [`Store`]. L'interface lit par
//! [`ReadStore`], ouvert en lecture seule.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::{M, Migrations};

mod agent;
mod purge;
mod write;

pub use purge::PurgeReport;
pub use tdj_core::model::{GameId, ProgramId, SessionId};
pub use write::{NewSession, Program, SessionProgress};

/// Nom du fichier de base dans le dossier de données.
pub const DATABASE_FILE: &str = "temps-de-jeu.db";

/// Variable d'environnement qui remplace le dossier de données (tests, mesures).
pub const DATA_DIR_ENV: &str = "TDJ_DATA_DIR";

static MIGRATIONS: LazyLock<Migrations<'static>> =
    LazyLock::new(|| Migrations::new(vec![M::up(include_str!("migrations/0001_initial.sql"))]));

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Migration(rusqlite_migration::Error),
    Io(std::io::Error),
    /// Le système ne donne aucun dossier de données et `TDJ_DATA_DIR` est vide.
    NoDataDir,
    /// Point de contrôle ou clôture d'une session absente ou déjà close.
    SessionNotOpen(SessionId),
    /// Session demandée pour un programme que la base ne connaît pas.
    UnknownProgram(ProgramId),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "base de données : {e}"),
            Error::Migration(e) => write!(f, "migration : {e}"),
            Error::Io(e) => write!(f, "dossier de données : {e}"),
            Error::NoDataDir => f.write_str("aucun dossier de données"),
            Error::UnknownProgram(id) => write!(f, "programme {} inconnu", id.0),
            Error::SessionNotOpen(id) => write!(f, "session {} absente ou déjà close", id.0),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

impl From<rusqlite_migration::Error> for Error {
    fn from(e: rusqlite_migration::Error) -> Self {
        Error::Migration(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Dossier de données : `TDJ_DATA_DIR` s'il est défini, sinon
/// `%LOCALAPPDATA%\Temps de Jeu`, `~/Library/Application Support/Temps de Jeu`
/// ou `$XDG_DATA_HOME/temps-de-jeu` (research.md R3).
pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    let (base, name) = if cfg!(windows) {
        (dirs::data_local_dir(), "Temps de Jeu")
    } else if cfg!(target_os = "macos") {
        (dirs::data_dir(), "Temps de Jeu")
    } else {
        (dirs::data_dir(), "temps-de-jeu")
    };
    base.map(|b| b.join(name)).ok_or(Error::NoDataDir)
}

/// Chemin de la base dans le dossier de données.
pub fn database_path() -> Result<PathBuf> {
    Ok(data_dir()?.join(DATABASE_FILE))
}

/// Accès en écriture, réservé à l'agent.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Ouvre la base, la crée au besoin avec son dossier, et applique les
    /// migrations en attente.
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        MIGRATIONS.to_latest(&mut conn)?;
        Ok(Store { conn })
    }

    /// À appeler au démarrage de l'agent : clôt les sessions restées
    /// ouvertes (FR-007) et purge les échéances passées pendant l'arrêt.
    pub fn on_agent_start(&mut self, now_ms: i64) -> Result<(usize, PurgeReport)> {
        let closed = self.close_open_sessions()?;
        let purged = self.purge_expired(now_ms)?;
        Ok((closed, purged))
    }

    /// Connexion brute, pour les tests et les requêtes pas encore écrites.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

/// Accès en lecture seule, pour l'interface.
pub struct ReadStore {
    conn: Connection,
}

impl ReadStore {
    /// Ouvre une base existante sans pouvoir y écrire. L'agent doit l'avoir
    /// créée et migrée.
    pub fn open(path: &Path) -> Result<ReadStore> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(ReadStore { conn })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        MIGRATIONS.validate().unwrap();
    }
}
