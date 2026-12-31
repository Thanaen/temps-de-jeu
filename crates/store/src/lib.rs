//! Stockage local de Temps de Jeu (research.md R3, data-model.md).
//!
//! Un seul écrivain, l'agent, par [`Store`]. L'interface lit par
//! [`ReadStore`], ouvert en lecture seule.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use rusqlite_migration::{M, Migrations};

mod coalesce;
mod corrections;
mod counted;
mod export;
mod friends;
mod game_detail;
mod history;
mod library;
mod live;
mod metadata;
#[cfg(feature = "perso")]
pub mod perso;
mod programs;
mod purge;
mod stats;
#[cfg(test)]
mod test_history;
mod wipe;
mod write;

pub use corrections::{Erasure, Refused};
pub use export::{Export, Format};
pub use friends::{GameFriend, SessionFriends};
pub use game_detail::{GameDetail, GameSession, PriorTime};
pub use history::{DaySession, HistoryDetail, HistoryPeriod};
pub use library::{AbsorbedGame, LastSession, LibraryGame, LibraryOrder};
pub use live::GameName;
pub use metadata::{MetadataOutcome, MetadataRequest, RETRY_AFTER_MS, SavedCover};
pub use programs::{DismissedProgram, UnrecognizedProgram};
pub use purge::PurgeReport;
pub use stats::{DayGame, DayTotal, GameTotal, OpenSession, WeekStats};
pub use tdj_core::model::{GameId, ProgramId, SessionId};
pub use write::{NewSession, Program, SessionProgress};

/// Nom du fichier de base dans le dossier de données.
pub const DATABASE_FILE: &str = "temps-de-jeu.db";

/// Variable d'environnement qui remplace le dossier de données (tests, mesures).
pub const DATA_DIR_ENV: &str = "TDJ_DATA_DIR";

/// Clé du réglage « Accès à Internet » dans `setting`, comme `set_setting`
/// la nomme (contracts/ipc.md).
const INTERNET_ACCESS: &str = "internet_access";

static MIGRATIONS: LazyLock<Migrations<'static>> = LazyLock::new(|| {
    Migrations::new(vec![
        M::up(include_str!("migrations/0001_initial.sql")),
        M::up(include_str!("migrations/0002_cover_tint.sql")),
        M::up(include_str!("migrations/0003_source_unknown.sql")),
        M::up(include_str!("migrations/0004_session_purge.sql")),
        M::up(include_str!("migrations/0005_friends.sql")),
    ])
});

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
    /// Correction contraire à l'état ou visant un objet absent.
    Refused(Refused),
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
            Error::Refused(Refused::NotFound) => f.write_str("correction : objet introuvable"),
            Error::Refused(Refused::Invalid) => f.write_str("correction contraire à l'état"),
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

impl From<Refused> for Error {
    fn from(refused: Refused) -> Error {
        Error::Refused(refused)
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
    if let Some(dir) = data_dir_override() {
        return Ok(dir);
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

fn data_dir_override() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// Le dossier de données est remplacé (`TDJ_DATA_DIR` : tests, mesures) : la
/// base n'est pas celle de l'utilisateur.
pub fn data_dir_overridden() -> bool {
    data_dir_override().is_some()
}

/// Chemin de la base dans le dossier de données.
pub fn database_path() -> Result<PathBuf> {
    Ok(data_dir()?.join(DATABASE_FILE))
}

/// Dossier des jaquettes, à côté de la base `database` : l'agent y écrit,
/// l'interface y lit les fichiers que cite `game_metadata.cover_file`.
pub fn covers_dir(database: &Path) -> PathBuf {
    database.with_file_name("covers")
}

/// Largeur, en pixels, à laquelle l'agent enregistre les jaquettes : deux
/// fois la plus grande que l'interface affiche, pour les écrans à haute
/// densité (docs/perf/jaquettes.md). Une jaquette n'est jamais redemandée :
/// l'interface ne doit pas en afficher de plus grande.
pub const COVER_SAVED_WIDTH: u32 = 192;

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
        // FULL : `fsync` du journal à chaque commit, pour qu'une coupure de
        // courant ne perde ni point de contrôle ni clôture (FR-007, #77).
        // fullfsync : sous macOS, `fsync` ne vide pas le cache du disque,
        // seul F_FULLFSYNC le fait ; sans effet ailleurs.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "fullfsync", true)?;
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

    /// Réglage « Accès à Internet » (FR-036) : actif tant qu'il n'a pas été
    /// coupé.
    pub fn internet_access(&self) -> Result<bool> {
        internet_access(&self.conn)
    }

    pub fn set_internet_access(&self, on: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![INTERNET_ACCESS, if on { "1" } else { "0" }],
        )?;
        Ok(())
    }

    /// Valeur d'une clé d'`app_state`.
    pub fn app_state(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_app_state(&self, key: &str, value: &str) -> Result<()> {
        set_app_state(&self.conn, key, value)
    }

    /// Nombre de lignes que la connexion a changées depuis son ouverture : ce
    /// qui bouge entre deux appels dit qu'une écriture a eu lieu.
    pub fn total_changes(&self) -> u64 {
        self.conn.total_changes()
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

    /// Réglage « Accès à Internet » (FR-036), tel que l'agent l'a écrit.
    pub fn internet_access(&self) -> Result<bool> {
        internet_access(&self.conn)
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

fn internet_access(conn: &Connection) -> Result<bool> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key = ?1",
            [INTERNET_ACCESS],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.as_deref() != Some("0"))
}

/// Pose une clé d'`app_state`, aussi dans une transaction.
fn set_app_state(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO app_state (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        MIGRATIONS.validate().unwrap();
    }

    #[test]
    fn the_writer_connection_syncs_every_commit() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let pragma = |name: &str| -> i64 {
            store
                .connection()
                .query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(
            (pragma("synchronous"), pragma("fullfsync")),
            (2, 1),
            "synchronous = FULL et fullfsync : FR-007 (#77)"
        );
    }

    #[test]
    fn internet_access_is_on_until_turned_off() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        assert!(store.internet_access().unwrap());
        store.set_internet_access(false).unwrap();
        assert!(!store.internet_access().unwrap());
        store.set_internet_access(true).unwrap();
        assert!(store.internet_access().unwrap());
        store.set_internet_access(false).unwrap();
        let read = ReadStore::open(&dir.path().join("t.db")).unwrap();
        assert!(!read.internet_access().unwrap());
    }

    #[test]
    fn app_state_keeps_the_last_value() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        assert_eq!(store.app_state("k").unwrap(), None);
        store.set_app_state("k", "1").unwrap();
        store.set_app_state("k", "2").unwrap();
        assert_eq!(store.app_state("k").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn total_changes_moves_with_writes_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        let before = store.total_changes();
        store.app_state("k").unwrap();
        assert_eq!(store.total_changes(), before);
        store.set_app_state("k", "1").unwrap();
        assert!(store.total_changes() > before);
    }
}
