//! Socket local entre l'agent et l'interface (T015, contracts/ipc.md).
//!
//! Tube nommé `\\.\pipe\temps-de-jeu-<utilisateur>` sous Windows, socket Unix
//! `temps-de-jeu.sock` ailleurs : dans `$XDG_RUNTIME_DIR` sous Linux, sinon
//! dans le dossier de données. Un message JSON par ligne.
//!
//! Le socket est aussi le verrou d'instance unique de l'agent : un second
//! agent qui ne peut pas s'y lier, parce qu'un premier répond, s'arrête. Le
//! socket de la fenêtre principale ([`Endpoint::window`]) garde de même la
//! fenêtre de l'interface.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

    /// Adresse du socket de la fenêtre principale, à côté de celle-ci :
    /// `-fenetre` s'ajoute au nom, avant l'extension s'il en a une
    /// (`temps-de-jeu-fenetre.sock`, `\\.\pipe\temps-de-jeu-<utilisateur>-fenetre`).
    pub fn window(&self) -> Endpoint {
        let path = Path::new(&self.0);
        // Un tube nommé n'a pas d'extension, même avec un point dans son nom.
        if cfg!(unix)
            && let (Some(stem), Some(extension)) = (path.file_stem(), path.extension())
        {
            let mut name = stem.to_os_string();
            name.push("-fenetre.");
            name.push(extension);
            return Endpoint(path.with_file_name(name).into_os_string());
        }
        let mut name = self.0.clone();
        name.push("-fenetre");
        Endpoint(name)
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
    /// Un autre processus tient déjà ce socket.
    AlreadyRunning,
    Io(io::Error),
}

impl std::fmt::Display for BindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BindError::AlreadyRunning => f.write_str("socket déjà tenu par un autre processus"),
            BindError::Io(e) => write!(f, "socket local : {e}"),
        }
    }
}

impl std::error::Error for BindError {}

/// Le socket lié, qui accepte les connexions : celles de l'interface côté
/// agent, celles des interfaces lancées ensuite côté fenêtre.
pub struct Server {
    listener: Listener,
    /// Unix : fichier de socket, retiré par [`Server::release`].
    socket_file: Option<PathBuf>,
    /// Unix : verrou tenu toute la vie de l'agent. Le système le relâche à
    /// la fin du processus, même brutale.
    _lock: Option<std::fs::File>,
}

impl Server {
    /// Se lie au socket, ou rend [`BindError::AlreadyRunning`] si un autre
    /// agent tient la place.
    ///
    /// Sous Windows, le tube nommé est créé en première instance : un second
    /// agent échoue, et une connexion d'essai confirme qu'un agent répond.
    /// Sous Unix, un fichier de socket survit à un arrêt brutal ; c'est donc
    /// un verrou exclusif sur `<socket>.lock` qui désigne l'agent en place.
    /// Qui obtient le verrou remplace sans risque un fichier de socket laissé
    /// derrière, et deux agents lancés ensemble ne peuvent pas se déloger.
    pub fn bind(endpoint: &Endpoint) -> Result<Server, BindError> {
        if let Some(dir) = endpoint.parent_dir() {
            std::fs::create_dir_all(dir).map_err(BindError::Io)?;
        }
        if cfg!(unix) {
            Self::bind_unix(endpoint)
        } else {
            Self::bind_windows(endpoint)
        }
    }

    fn bind_unix(endpoint: &Endpoint) -> Result<Server, BindError> {
        let socket_file = PathBuf::from(endpoint.as_os_str());
        let mut lock_path = socket_file.clone().into_os_string();
        lock_path.push(".lock");
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(BindError::Io)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Err(BindError::AlreadyRunning),
            Err(std::fs::TryLockError::Error(e)) => return Err(BindError::Io(e)),
        }
        // Le verrou est à nous : un fichier de socket présent est orphelin.
        let listener = ListenerOptions::new()
            .name(endpoint.name().map_err(BindError::Io)?)
            .try_overwrite(true)
            .max_spin_time(Duration::from_secs(1))
            .create_sync()
            .map_err(BindError::Io)?;
        Ok(Server {
            listener,
            socket_file: Some(socket_file),
            _lock: Some(lock),
        })
    }

    fn bind_windows(endpoint: &Endpoint) -> Result<Server, BindError> {
        let created = ListenerOptions::new()
            .name(endpoint.name().map_err(BindError::Io)?)
            .create_sync();
        match created {
            Ok(listener) => Ok(Server {
                listener,
                socket_file: None,
                _lock: None,
            }),
            Err(e) => {
                if Stream::connect(endpoint.name().map_err(BindError::Io)?).is_ok() {
                    Err(BindError::AlreadyRunning)
                } else {
                    Err(BindError::Io(e))
                }
            }
        }
    }

    /// Attend la prochaine connexion.
    pub fn accept(&self) -> io::Result<Connection> {
        Ok(Connection::new(self.listener.accept()?))
    }

    /// Retire le fichier de socket : à l'arrêt de l'agent, ou avant une
    /// sortie qui ne passe pas par la libération normale
    /// (`std::process::exit`). Sans effet sous Windows.
    pub fn release(&self) {
        if let Some(file) = &self.socket_file {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Une connexion, côté agent ou côté interface : deux moitiés sur un même
/// flux, que [`Connection::split`] confie à deux fils.
pub struct Connection {
    inbox: Inbox,
    outbox: Outbox,
}

impl Connection {
    fn new(stream: Stream) -> Connection {
        // `&Stream` lit et écrit : un même flux sert aux deux moitiés.
        let stream = Arc::new(stream);
        Connection {
            inbox: Inbox {
                reader: BufReader::new(Shared(Arc::clone(&stream))),
                line: String::new(),
            },
            outbox: Outbox { stream },
        }
    }

    /// Côté interface : se connecte au socket.
    pub fn connect(endpoint: &Endpoint) -> io::Result<Connection> {
        Ok(Connection::new(Stream::connect(endpoint.name()?)?))
    }

    /// Envoie un message, sur une ligne.
    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        self.outbox.send(message)
    }

    /// Reçoit le message suivant ; `None` quand l'autre côté a fermé. Une
    /// ligne qui ne se décode pas rend une erreur `InvalidData`.
    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<Option<T>> {
        self.inbox.recv()
    }

    /// Sépare la connexion en une moitié qui lit et une moitié qui écrit : le
    /// fil qui attend un message ne retient pas celui qui écrit. Ce qui était
    /// déjà lu après le `hello` reste à lire.
    pub fn split(self) -> (Inbox, Outbox) {
        (self.inbox, self.outbox)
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

struct Shared(Arc<Stream>);

impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

/// Moitié d'une [`Connection`] qui lit.
pub struct Inbox {
    reader: BufReader<Shared>,
    line: String,
}

impl Inbox {
    /// Comme [`Connection::recv`].
    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<Option<T>> {
        self.line.clear();
        if self.reader.read_line(&mut self.line)? == 0 {
            return Ok(None);
        }
        protocol::decode(&self.line)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}

/// Moitié d'une [`Connection`] qui écrit.
pub struct Outbox {
    stream: Arc<Stream>,
}

impl Outbox {
    /// Comme [`Connection::send`].
    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        let mut writer = &*self.stream;
        writer.write_all(protocol::encode(message).as_bytes())?;
        writer.flush()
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
    fn the_window_socket_sits_next_to_the_agent_one() {
        let (agent, window) = if cfg!(windows) {
            (
                r"\\.\pipe\temps-de-jeu-joueur",
                r"\\.\pipe\temps-de-jeu-joueur-fenetre",
            )
        } else {
            (
                "/run/user/1000/temps-de-jeu.sock",
                "/run/user/1000/temps-de-jeu-fenetre.sock",
            )
        };
        assert_eq!(Endpoint::new(agent).window(), Endpoint::new(window));
        if cfg!(unix) {
            assert_eq!(
                Endpoint::new("/tmp/agent").window(),
                Endpoint::new("/tmp/agent-fenetre")
            );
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
    fn halves_keep_what_was_already_read_and_work_apart() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "split");
        let server = Server::bind(&endpoint).unwrap();
        let agent = thread::spawn(move || {
            let mut conn = server.accept().unwrap();
            conn.hello::<UiMessage>(&Hello::current("agent")).unwrap();
            // Le message qui suit le `hello` est peut-être déjà dans le tampon.
            thread::sleep(Duration::from_millis(100));
            let (mut inbox, mut outbox) = conn.split();
            let first = inbox.recv::<UiMessage>().unwrap();
            outbox.send(&AgentMessage::DataChanged).unwrap();
            let second = inbox.recv::<UiMessage>().unwrap();
            let end = inbox.recv::<UiMessage>().unwrap();
            (first, second, end)
        });

        let mut conn = Connection::connect(&endpoint).unwrap();
        conn.hello::<AgentMessage>(&Hello::current("ui")).unwrap();
        conn.send(&UiMessage::Quit { request_id: 1 }).unwrap();
        assert_eq!(
            conn.recv::<AgentMessage>().unwrap(),
            Some(AgentMessage::DataChanged)
        );
        conn.send(&UiMessage::Quit { request_id: 2 }).unwrap();
        drop(conn);

        let (first, second, end) = agent.join().unwrap();
        assert_eq!(first, Some(UiMessage::Quit { request_id: 1 }));
        assert_eq!(second, Some(UiMessage::Quit { request_id: 2 }));
        assert_eq!(end, None);
    }

    #[test]
    fn second_server_sees_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "single");
        let first = Server::bind(&endpoint).unwrap();
        assert!(matches!(
            Server::bind(&endpoint),
            Err(BindError::AlreadyRunning)
        ));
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

    /// Deux agents lancés ensemble alors qu'un fichier orphelin traîne :
    /// un seul garde la place, et c'est bien lui qui répond.
    #[cfg(unix)]
    #[test]
    fn simultaneous_starts_over_a_stale_file_keep_one_agent() {
        // Pas de `fork` d'un autre test pendant la course.
        let _no_forks = crate::test_forks::FORKS
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "race");
        std::fs::create_dir_all(endpoint.parent_dir().unwrap()).unwrap();
        drop(
            ListenerOptions::new()
                .name(endpoint.name().unwrap())
                .reclaim_name(false)
                .create_sync()
                .unwrap(),
        );
        for _ in 0..20 {
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
            let starts: Vec<_> = (0..2)
                .map(|_| {
                    let (endpoint, barrier) = (endpoint.clone(), barrier.clone());
                    thread::spawn(move || {
                        barrier.wait();
                        Server::bind(&endpoint)
                    })
                })
                .collect();
            let results: Vec<_> = starts.into_iter().map(|t| t.join().unwrap()).collect();
            let mut winners: Vec<_> = results.into_iter().filter_map(Result::ok).collect();
            assert_eq!(winners.len(), 1);
            let winner = winners.pop().unwrap();
            let serving = thread::spawn(move || winner.accept().map(drop));
            Connection::connect(&endpoint).unwrap();
            serving.join().unwrap().unwrap();
            // Le gagnant parti sans nettoyer, le fichier redevient orphelin.
        }
    }

    #[test]
    fn released_server_leaves_no_socket_file() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = endpoint(&dir, "release");
        let server = Server::bind(&endpoint).unwrap();
        server.release();
        if cfg!(unix) {
            assert!(!Path::new(endpoint.as_os_str()).exists());
        }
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
        let conn = Connection::connect(&endpoint).unwrap();
        let mut raw = &*conn.outbox.stream;
        raw.write_all(b"pas du JSON\n").unwrap();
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
