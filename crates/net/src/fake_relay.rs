//! Un faux relais local pour les tests : chaque requête reçoit la réponse
//! de la route de même chemin, sinon 404.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread;

use crate::{Client, Relay};

pub struct Server {
    base: String,
    requests: mpsc::Receiver<Vec<String>>,
}

impl Server {
    pub fn start(routes: Vec<(&'static str, Vec<u8>)>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (sent, requests) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 {
                        break;
                    }
                    let line = line.trim_end().to_owned();
                    if line.is_empty() {
                        break;
                    }
                    request.push(line);
                }
                let path = request[0].split(' ').nth(1).unwrap_or("").to_owned();
                let response = routes
                    .iter()
                    .find(|(route, _)| path == *route)
                    .map(|(_, response)| response.clone())
                    .unwrap_or_else(|| bare("404 Not Found"));
                // Noté avant de répondre : le client n'a sa réponse qu'une
                // fois la requête rangée.
                if sent.send(request).is_err() {
                    break;
                }
                let mut stream = stream;
                stream.write_all(&response).unwrap();
            }
        });
        Server { base, requests }
    }

    /// Le relais à cette adresse, donnée sans `/` final comme on pourrait
    /// l'écrire dans `TDJ_RELAY_URL`.
    pub fn relay(&self) -> Relay {
        local(&self.base)
    }

    pub fn address(&self) -> &str {
        &self.base
    }

    /// Les requêtes reçues jusqu'ici, dans l'ordre : ligne de requête puis
    /// en-têtes.
    pub fn requests(&self) -> Vec<Vec<String>> {
        self.requests.try_iter().collect()
    }

    /// Les lignes de requête reçues jusqu'ici, dans l'ordre.
    pub fn request_lines(&self) -> Vec<String> {
        self.requests().into_iter().map(|r| r[0].clone()).collect()
    }
}

/// Un relais à une adresse où personne n'écoute.
pub fn nobody_listening() -> Relay {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    drop(listener);
    local(&base)
}

/// Sans proxy : le serveur de test est local, quel que soit `HTTPS_PROXY`.
fn local(base: &str) -> Relay {
    let client = OnceLock::new();
    let _ = client.set(Client::build(None, false));
    Relay::at(base.to_owned(), client)
}

pub fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let mut response = head.into_bytes();
    response.extend_from_slice(body);
    response
}

pub fn ok(content_type: &str, body: &[u8]) -> Vec<u8> {
    response("200 OK", &[("Content-Type", content_type)], body)
}

pub fn json(body: &str) -> Vec<u8> {
    ok("application/json", body.as_bytes())
}

pub fn bare(status: &str) -> Vec<u8> {
    response(status, &[], b"")
}
