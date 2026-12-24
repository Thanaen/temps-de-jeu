//! Les fichiers d'une nouvelle version (FR-038, contracts/proxy.md,
//! `/updates/`) : la liste des paquets d'un canal et les paquets eux-mêmes.
//! Le relais renvoie vers GitHub, qui les publie et voit donc l'adresse IP,
//! mais aucun jeu. La requête ne porte aucun identifiant.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::{Client, Error, relay_address};

/// La liste nomme les paquets de la dernière version et de la précédente.
const FEED_LIMIT: u64 = 4 * 1024 * 1024;
/// Un paquet plus gros que ça n'est pas celui de l'app.
const PACKAGE_LIMIT: u64 = 512 * 1024 * 1024;
/// Délai d'une connexion ou d'une lecture. Un paquet n'a pas de délai global,
/// qu'une connexion lente dépasserait à chaque essai.
const STALL: Duration = Duration::from_secs(60);
/// « Accès à Internet » est relu à chaque morceau d'un paquet.
const CHUNK: usize = 64 * 1024;

pub struct Releases {
    /// Finit toujours par `/`.
    base: String,
    /// Créé à la première requête, comme celui du relais.
    client: OnceLock<Client>,
}

impl Releases {
    pub fn new() -> Releases {
        Releases::at(&relay_address(), OnceLock::new())
    }

    fn at(relay: &str, client: OnceLock<Client>) -> Releases {
        Releases {
            base: format!("{}/updates/", relay.trim_end_matches('/')),
            client,
        }
    }

    /// La liste des paquets du canal `channel` (`win`, `linux`…), en JSON.
    pub fn feed(&self, channel: &str) -> Result<String, Error> {
        let mut response = self.get(&format!("releases.{channel}.json"))?;
        Ok(response
            .body_mut()
            .with_config()
            .limit(FEED_LIMIT)
            .read_to_string()?)
    }

    /// Écrit le paquet `name` dans `to`. L'appelant vérifie son empreinte.
    /// S'arrête en route si `online` passe à `false` (FR-036).
    pub fn download(&self, name: &str, to: &Path, online: &AtomicBool) -> Result<(), Error> {
        let mut response = self.get(name)?;
        let mut file = std::fs::File::create(to).map_err(Error::Write)?;
        let mut body = response
            .body_mut()
            .with_config()
            .limit(PACKAGE_LIMIT)
            .reader();
        let mut chunk = vec![0; CHUNK];
        while online.load(Ordering::Relaxed) {
            let read = body.read(&mut chunk).map_err(ureq::Error::from)?;
            if read == 0 {
                return Ok(());
            }
            file.write_all(&chunk[..read]).map_err(Error::Write)?;
        }
        Err(Error::Cut)
    }

    fn get(&self, name: &str) -> Result<ureq::http::Response<ureq::Body>, Error> {
        let response = self
            .client
            .get_or_init(Client::new)
            .agent
            .get(format!("{}{name}", self.base))
            .config()
            // Une redirection ne quitte jamais HTTPS.
            .https_only(self.base.starts_with("https://"))
            .timeout_global(None)
            .timeout_connect(Some(STALL))
            .timeout_recv_response(Some(STALL))
            .timeout_per_read(Some(STALL))
            .build()
            .call()?;
        match response.status().as_u16() {
            200 => Ok(response),
            status => Err(Error::Status(status)),
        }
    }
}

impl Default for Releases {
    fn default() -> Releases {
        Releases::new()
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;
    use crate::fake_relay::{Server, json, ok, response};

    fn releases(server: &Server) -> Releases {
        let client = OnceLock::new();
        let _ = client.set(Client::with_proxy(None));
        Releases::at(server.address(), client)
    }

    /// Le relais renvoie vers le fichier publié, et rien dans la requête ne
    /// distingue une installation d'une autre.
    #[test]
    fn follows_the_relay_to_the_published_file() {
        let moved = response("302 Found", &[("Location", "/publie.json")], b"");
        let server = Server::start(vec![
            ("/updates/releases.win.json", moved),
            ("/publie.json", json(r#"{"Assets":[]}"#)),
        ]);
        assert_eq!(releases(&server).feed("win").unwrap(), r#"{"Assets":[]}"#);
        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        for request in requests {
            assert!(!request[0].contains('?'), "{request:?}");
            for header in &request[1..] {
                let name = header.split(':').next().unwrap().to_ascii_lowercase();
                assert!(
                    ["accept", "accept-encoding", "host", "user-agent"].contains(&name.as_str()),
                    "{header}"
                );
            }
            assert!(
                request
                    .iter()
                    .any(|line| line.eq_ignore_ascii_case("user-agent: temps-de-jeu"))
            );
        }
    }

    #[test]
    fn writes_the_package_and_says_when_it_is_missing() {
        let server = Server::start(vec![(
            "/updates/paquet.nupkg",
            ok("application/octet-stream", b"contenu"),
        )]);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("paquet.partial");
        let releases = releases(&server);
        let online = AtomicBool::new(true);
        releases.download("paquet.nupkg", &to, &online).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"contenu");
        assert!(matches!(
            releases.download("absent.nupkg", &to, &online),
            Err(Error::Status(404))
        ));
    }

    /// FR-036 : le reste du paquet n'est pas lu.
    #[test]
    fn turning_internet_access_off_stops_a_download() {
        const HALF: usize = 4 * CHUNK;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let client = OnceLock::new();
        let _ = client.set(Client::with_proxy(None));
        let releases = Releases::at(&address, client);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("paquet.partial");
        let online = AtomicBool::new(true);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", 2 * HALF);
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&[0; HALF]).unwrap();
                online.store(false, Ordering::Relaxed);
                // L'app a pu déjà raccrocher.
                let _ = stream.write_all(&[0; HALF]);
            });
            assert!(matches!(
                releases.download("paquet.nupkg", &to, &online),
                Err(Error::Cut)
            ));
        });
        assert!(std::fs::metadata(&to).unwrap().len() < 2 * HALF as u64);
    }
}
