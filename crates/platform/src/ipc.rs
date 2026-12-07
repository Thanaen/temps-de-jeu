//! Socket local entre l'agent et l'interface (T015, contracts/ipc.md).
//!
//! Tube nommé `\\.\pipe\temps-de-jeu-<utilisateur>` sous Windows, socket Unix
//! `temps-de-jeu.sock` ailleurs : dans `$XDG_RUNTIME_DIR` sous Linux, sinon
//! dans le dossier de données. Un message JSON par ligne.
//!
//! Le socket est aussi le verrou d'instance unique de l'agent : un second
//! agent qui ne peut pas s'y lier, parce qu'un premier répond, s'arrête.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{GenericFilePath, Listener, ListenerOptions, Name, Stream};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tdj_core::protocol::{self, Hello};

/// Variable d'environnement qui remplace l'adresse du socket : un chemin de
/// fichier, ou `\\.\pipe\<nom>` sous Windows. Sert aux tests et aux mesures.
pub const ENDPOINT_ENV: &str = "TDJ_IPC_ENDPOINT";

/// Adresse du socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint(OsString);

impl Endpoint {
    /// Adresse explicite : chemin de fichier, ou `\\.\pipe\<nom>` sous Windows.
    pub fn new(path: impl Into<OsString>) -> Endpoint {
        Endpoint(path.into())
    }

    /// Adresse de l'utilisateur courant : `TDJ_IPC_ENDPOINT` s'il est défini,
    /// sinon celle de contracts/ipc.md. `data_dir` sert là où le système n'a
    /// pas de dossier d'exécution propre à l'utilisateur.
    pub fn for_current_user(data_dir: &Path) -> Endpoint {
        if let Some(path) = std::env::var_os(ENDPOINT_ENV).filter(|p| !p.is_empty()) {
            return Endpoint(path);
        }
        if cfg!(windows) {
            let user = std::env::var("USERNAME").unwrap_or_default();
            let user: String = user
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            return Endpoint(format!(r"\\.\pipe\temps-de-jeu-{user}").into());
        }
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|d| cfg!(target_os = "linux") && !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.to_path_buf());
        Endpoint(dir.join("temps-de-jeu.sock").into_os_string())
    }

    pub fn as_os_str(&self) -> &std::ffi::OsStr {
        &self.0
    }

    fn name(&self) -> io::Result<Name<'_>> {
        self.0.as_os_str().to_fs_name::<GenericFilePath>()
    }

    /// Dossier à créer avant de lier un socket Unix.
    fn parent_dir(&self) -> Option<&Path> {
        if cfg!(windows) {
            return None;
        }
        Path::new(&self.0)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
    }
}

#[derive(Debug)]
pub enum BindError {
    /// Un agent répond déjà sur ce socket.
    AlreadyRunning,
    Io(io::Error),
}

impl std::fmt::Display for BindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BindError::AlreadyRunning => f.write_str("un agent tourne déjà"),
            BindError::Io(e) => write!(f, "socket local : {e}"),
        }
    }
}

impl std::error::Error for BindError {}

/// Côté agent : le socket lié, qui accepte les connexions de l'interface.
pub struct Server {
    listener: Listener,
}

impl Server {
    /// Se lie au socket, ou rend [`BindError::AlreadyRunning`] si un agent y
    /// répond. Un fichier de socket laissé par un agent arrêté brutalement
    /// est remplacé.
    pub fn bind(endpoint: &Endpoint) -> Result<Server, BindError> {
        if let Some(dir) = endpoint.parent_dir() {
            std::fs::create_dir_all(dir).map_err(BindError::Io)?;
        }
        let create = |overwrite: bool| {
            ListenerOptions::new()
                .name(endpoint.name()?)
                .try_overwrite(overwrite)
                .max_spin_time(Duration::from_secs(1))
                .create_sync()
        };
        match create(false) {
            Ok(listener) => Ok(Server { listener }),
            Err(first) => {
                if Stream::connect(endpoint.name().map_err(BindError::Io)?).is_ok() {
                    return Err(BindError::AlreadyRunning);
                }
                // Personne ne répond : fichier orphelin (Unix). Sous Windows,
                // un tube nommé disparaît avec son processus, l'erreur est réelle.
                if cfg!(unix) && first.kind() == io::ErrorKind::AddrInUse {
                    return create(true)
                        .map(|listener| Server { listener })
                        .map_err(BindError::Io);
                }
                Err(BindError::Io(first))
            }
        }
    }

    /// Attend la prochaine connexion.
    pub fn accept(&self) -> io::Result<Connection> {
        Ok(Connection::new(self.listener.accept()?))
    }
}

/// Une connexion, côté agent ou côté interface.
pub struct Connection {
    /// On écrit par `&Stream`, sous le tampon de lecture.
    stream: BufReader<Stream>,
    line: String,
}

impl Connection {
    fn new(stream: Stream) -> Connection {
        Connection {
            stream: BufReader::new(stream),
            line: String::new(),
        }
    }

    fn write_raw(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut writer = self.stream.get_ref();
        writer.write_all(bytes)?;
        writer.flush()
    }

    /// Côté interface : se connecte au socket.
    pub fn connect(endpoint: &Endpoint) -> io::Result<Connection> {
        Ok(Connection::new(Stream::connect(endpoint.name()?)?))
    }

    /// Envoie un message, sur une ligne.
    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        self.write_raw(protocol::encode(message).as_bytes())
    }

    /// Reçoit le message suivant ; `None` quand l'autre côté a fermé. Une
    /// ligne qui ne se décode pas rend une erreur `InvalidData`.
    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<Option<T>> {
        self.line.clear();
        if self.stream.read_line(&mut self.line)? == 0 {
            return Ok(None);
        }
        protocol::decode(&self.line)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Premier échange (contracts/ipc.md) : envoie notre `hello`, rend celui
    /// de l'autre côté. Les deux côtés envoient avant de lire, ce qui ne
    /// bloque pas. Le premier message reçu doit être un `hello`.
    pub fn hello<Incoming>(&mut self, ours: &Hello) -> io::Result<Hello>
    where
        Incoming: DeserializeOwned + IntoHello,
    {
        #[derive(Serialize)]
        #[serde(tag = "type", rename = "hello")]
        struct Out<'a> {
            #[serde(flatten)]
            hello: &'a Hello,
        }
        self.send(&Out { hello: ours })?;
        match self.recv::<Incoming>()? {
            Some(message) => message.into_hello().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "premier message autre que hello",
                )
            }),
            None => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
}

/// Un message qui peut être un `hello` : `AgentMessage` ou `UiMessage`.
pub trait IntoHello {
    fn into_hello(self) -> Option<Hello>;
}

impl IntoHello for protocol::AgentMessage {
    fn into_hello(self) -> Option<Hello> {
        match self {
            protocol::AgentMessage::Hello(hello) => Some(hello),
            _ => None,
        }
    }
}

impl IntoHello for protocol::UiMessage {
    fn into_hello(self) -> Option<Hello> {
        match self {
            protocol::UiMessage::Hello(hello) => Some(hello),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use tdj_core::protocol::{AgentMessage, UiMessage};

    use super::*;

    /// Adresse propre au test : un fichier dans un dossier temporaire, ou un
    /// tube nommé unique sous Windows.
    fn endpoint(dir: &tempfile::TempDir, name: &str) -> Endpoint {
        if cfg!(windows) {
            Endpoint::new(format!(r"\\.\pipe\tdj-test-{}-{name}", std::process::id()))
        } else {
            Endpoint::new(dir.path().join("run").join(format!("{name}.sock")))
        }
    }

    #[test]
    fn hello_crosses_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "hello");
        let server = Server::bind(&endpoint).unwrap();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            let theirs = conn.hello::<UiMessage>(&Hello::current("agent")).unwrap();
            let next = conn.recv::<UiMessage>().unwrap();
            (theirs, next)
        });

        let mut conn = Connection::connect(&endpoint).unwrap();
        let theirs = conn.hello::<AgentMessage>(&Hello::current("ui")).unwrap();
        assert_eq!(theirs, Hello::current("agent"));
        conn.send(&UiMessage::Quit { request_id: 3 }).unwrap();
        drop(conn);

        let (ui_hello, next) = agent.join().unwrap();
        assert_eq!(ui_hello, Hello::current("ui"));
        assert_eq!(next, Some(UiMessage::Quit { request_id: 3 }));
    }

    #[test]
    fn second_server_sees_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "single");
        let first = Server::bind(&endpoint).unwrap();
        let accepting = thread::spawn(move || {
            // Le second agent se connecte pour vérifier : on l'accepte.
            let _ = first.accept();
            first
        });
        assert!(matches!(
            Server::bind(&endpoint),
            Err(BindError::AlreadyRunning)
        ));
        let first = accepting.join().unwrap();
        drop(first);
        // Le premier parti, la place est libre.
        Server::bind(&endpoint).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn stale_socket_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "stale");
        std::fs::create_dir_all(endpoint.parent_dir().unwrap()).unwrap();
        // Un agent arrêté brutalement laisse son fichier derrière lui.
        let crashed = ListenerOptions::new()
            .name(endpoint.name().unwrap())
            .reclaim_name(false)
            .create_sync()
            .unwrap();
        drop(crashed);
        assert!(Path::new(endpoint.as_os_str()).exists());
        let server = Server::bind(&endpoint).unwrap();
        drop(server);
    }

    #[test]
    fn garbage_is_invalid_data() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "garbage");
        let server = Server::bind(&endpoint).unwrap();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            conn.recv::<UiMessage>().unwrap_err().kind()
        });
        let mut conn = Connection::connect(&endpoint).unwrap();
        conn.write_raw(b"pas du JSON\n").unwrap();
        assert_eq!(agent.join().unwrap(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn default_endpoint_is_per_user() {
        let data = Path::new("/donnees");
        let endpoint = Endpoint::for_current_user(data);
        let text = endpoint.as_os_str().to_string_lossy().into_owned();
        if std::env::var_os(ENDPOINT_ENV).is_some() {
            return;
        }
        if cfg!(windows) {
            assert!(text.starts_with(r"\\.\pipe\temps-de-jeu-"), "{text}");
        } else {
            assert!(text.ends_with("temps-de-jeu.sock"), "{text}");
        }
    }
}
