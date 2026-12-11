use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;

use super::*;

/// Sans proxy : le serveur de test est local, quel que soit `HTTPS_PROXY`.
fn client() -> Client {
    Client::with_proxy(None)
}

/// Un faux relais local qui sert `response` à une seule requête et rend ce
/// qu'il a reçu.
fn serve(response: &str) -> (String, mpsc::Receiver<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let response = response.to_owned();
    let (sent, received) = mpsc::channel();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let line = line.trim_end().to_owned();
            if line.is_empty() {
                break;
            }
            request.push(line);
        }
        let mut stream = stream;
        stream.write_all(response.as_bytes()).unwrap();
        let _ = sent.send(request);
    });
    (url, received)
}

fn ok(body: &str, etag: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: {etag}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn bare(status: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}

/// Les en-têtes, en minuscules, sans leur valeur.
fn header_names(request: &[String]) -> Vec<String> {
    let mut names: Vec<String> = request[1..]
        .iter()
        .map(|line| line.split(':').next().unwrap().to_ascii_lowercase())
        .collect();
    names.sort();
    names
}

#[test]
fn the_latest_release_and_its_etag() {
    let body = r#"{"tag":"v1.2.0"}"#;
    let (url, request) = serve(&ok(body, "\"abc\""));
    let fetched = latest_release(&client(), &url, None).unwrap();
    assert_eq!(
        fetched,
        Fetched::Latest {
            tag: "v1.2.0".to_owned(),
            etag: Some("\"abc\"".to_owned()),
        }
    );
    let request = request.recv().unwrap();
    assert_eq!(request[0], "GET /v1/release/latest HTTP/1.1");
}

/// FR-038 : rien qui identifie la personne ou l'installation, pas même la
/// version de l'app.
#[test]
fn the_request_carries_nothing_about_the_user() {
    let (url, request) = serve(&bare("304 Not Modified"));
    assert_eq!(
        latest_release(&client(), &url, Some("\"abc\"")).unwrap(),
        Fetched::NotModified
    );
    let request = request.recv().unwrap();
    assert_eq!(
        header_names(&request),
        [
            "accept",
            "accept-encoding",
            "host",
            "if-none-match",
            "user-agent"
        ]
    );
    assert!(request.contains(&"user-agent: temps-de-jeu".to_owned()));
    assert!(request.contains(&"if-none-match: \"abc\"".to_owned()));
}

#[test]
fn no_release_yet() {
    let (url, _request) = serve(&ok(r#"{"tag":null}"#, "\"x\""));
    assert_eq!(
        latest_release(&client(), &url, None).unwrap(),
        Fetched::NoRelease
    );
}

/// Un relais absent ou en panne n'est jamais « aucune version publiée ».
#[test]
fn a_refusal_is_an_error() {
    for (status, code) in [("404 Not Found", 404), ("502 Bad Gateway", 502)] {
        let (url, _request) = serve(&bare(status));
        assert!(matches!(
            latest_release(&client(), &url, None),
            Err(Error::Status(s)) if s == code
        ));
    }
}

#[test]
fn an_unreadable_body_is_an_error() {
    let (url, _request) = serve(&ok("<html>", "\"x\""));
    assert!(matches!(
        latest_release(&client(), &url, None),
        Err(Error::Body(_))
    ));
}

#[test]
fn nobody_listening_is_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    drop(listener);
    assert!(matches!(
        latest_release(&client(), &url, None),
        Err(Error::Http(_))
    ));
}
