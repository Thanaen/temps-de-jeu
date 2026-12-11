use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;

use super::*;

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];

fn client() -> Client {
    Client::with_proxy(None)
}

/// Un faux relais local : chaque requête reçoit la réponse de la route de
/// même chemin, sinon 404. Rend l'adresse et les lignes de requête reçues.
struct Server {
    base: String,
    requests: mpsc::Receiver<Vec<String>>,
}

impl Server {
    fn start(routes: Vec<(&'static str, Vec<u8>)>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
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

    /// Les lignes de requête reçues jusqu'ici, dans l'ordre.
    fn request_lines(&self) -> Vec<String> {
        self.requests.try_iter().map(|r| r[0].clone()).collect()
    }
}

fn ok(content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body);
    response
}

fn json(body: &str) -> Vec<u8> {
    ok("application/json", body.as_bytes())
}

fn bare(status: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

fn steam(server: &Server, id: &str) -> Result<Fetched, Error> {
    fetch(&client(), &server.base, Shop::Steam, id, &|| true)
}

fn gog(server: &Server, id: &str) -> Result<Fetched, Error> {
    fetch(&client(), &server.base, Shop::Gog, id, &|| true)
}

fn hades() -> Server {
    Server::start(vec![
        (
            "/v1/steam/1145360",
            json(r#"{"known":true,"name":"Hades","cover":true}"#),
        ),
        ("/v1/steam/1145360/cover", ok("image/jpeg", JPEG)),
    ])
}

#[test]
fn a_game_brings_its_name_and_its_cover() {
    let server = hades();
    assert_eq!(
        steam(&server, "1145360").unwrap(),
        Fetched::Found(Metadata {
            official_name: Some("Hades".into()),
            cover: Some(Cover {
                bytes: JPEG.to_vec(),
                format: ImageFormat::Jpeg,
            }),
        })
    );
    // FR-034 : la boutique et l'identifiant du jeu, rien d'autre.
    assert_eq!(
        server.request_lines(),
        [
            "GET /v1/steam/1145360 HTTP/1.1",
            "GET /v1/steam/1145360/cover HTTP/1.1"
        ]
    );
}

#[test]
fn a_gog_game_is_asked_under_gog() {
    let server = Server::start(vec![(
        "/v1/gog/1207658924",
        json(r#"{"known":true,"name":"The Witcher: Enhanced Edition","cover":false}"#),
    )]);
    assert_eq!(
        gog(&server, "1207658924").unwrap(),
        Fetched::Found(Metadata {
            official_name: Some("The Witcher: Enhanced Edition".into()),
            cover: None,
        })
    );
    assert_eq!(server.request_lines(), ["GET /v1/gog/1207658924 HTTP/1.1"]);
}

#[test]
fn a_game_the_shop_does_not_know_is_unknown() {
    let server = Server::start(vec![("/v1/steam/7", json(r#"{"known":false}"#))]);
    assert_eq!(steam(&server, "7").unwrap(), Fetched::Unknown);
}

#[test]
fn a_game_without_name_or_cover_is_still_found() {
    let server = Server::start(vec![(
        "/v1/gog/3",
        json(r#"{"known":true,"name":"  ","cover":false}"#),
    )]);
    assert_eq!(
        gog(&server, "3").unwrap(),
        Fetched::Found(Metadata {
            official_name: None,
            cover: None,
        })
    );
    assert_eq!(server.request_lines().len(), 1, "pas de jaquette demandée");
}

/// Le relais absent, en panne ou plein : à retenter plus tard, jamais un jeu
/// inconnu.
#[test]
fn a_relay_that_does_not_answer_well_is_an_error_to_retry() {
    for (response, expected) in [
        (bare("404 Not Found"), 404),
        (bare("502 Bad Gateway"), 502),
        (bare("503 Service Unavailable"), 503),
        (bare("429 Too Many Requests"), 429),
    ] {
        let server = Server::start(vec![("/v1/steam/7", response)]);
        assert!(matches!(steam(&server, "7"), Err(Error::Status(s)) if s == expected));
    }
    let server = Server::start(vec![("/v1/steam/7", json("<html>"))]);
    assert!(matches!(steam(&server, "7"), Err(Error::Body(_))));
}

#[test]
fn nobody_listening_is_an_error_to_retry() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    drop(listener);
    assert!(matches!(
        fetch(&client(), &base, Shop::Steam, "7", &|| true),
        Err(Error::Http(_))
    ));
}

#[test]
fn a_missing_cover_is_no_cover() {
    for cover in [bare("404 Not Found"), ok("text/html", b"<html>")] {
        let server = Server::start(vec![
            (
                "/v1/steam/1145360",
                json(r#"{"known":true,"name":"Hades","cover":true}"#),
            ),
            ("/v1/steam/1145360/cover", cover),
        ]);
        let Fetched::Found(found) = steam(&server, "1145360").unwrap() else {
            panic!("jeu connu");
        };
        assert_eq!(found.official_name.as_deref(), Some("Hades"));
        assert_eq!(found.cover, None);
    }
}

#[test]
fn a_cover_refused_by_the_relay_is_an_error_to_retry() {
    let server = Server::start(vec![
        (
            "/v1/steam/1145360",
            json(r#"{"known":true,"name":"Hades","cover":true}"#),
        ),
        ("/v1/steam/1145360/cover", bare("503 Service Unavailable")),
    ]);
    assert!(matches!(steam(&server, "1145360"), Err(Error::Status(503))));
}

#[test]
fn an_id_that_is_not_a_number_never_reaches_the_network() {
    let server = Server::start(vec![]);
    for id in [
        "",
        "0",
        "000",
        "12a",
        "1/../2",
        "-3",
        "99999999999999999999999",
    ] {
        assert_eq!(steam(&server, id).unwrap(), Fetched::Unknown);
        assert_eq!(gog(&server, id).unwrap(), Fetched::Unknown);
    }
    assert!(server.request_lines().is_empty());
}

/// Le relais n'accepte qu'une écriture par jeu : sans zéro en tête.
#[test]
fn an_id_is_written_without_leading_zeros() {
    let server = Server::start(vec![("/v1/steam/42", json(r#"{"known":false}"#))]);
    assert_eq!(steam(&server, "0042").unwrap(), Fetched::Unknown);
    assert_eq!(server.request_lines(), ["GET /v1/steam/42 HTTP/1.1"]);
}

#[test]
fn formats_are_recognized_by_their_first_bytes() {
    assert_eq!(ImageFormat::sniff(JPEG), Some(ImageFormat::Jpeg));
    assert_eq!(
        ImageFormat::sniff(b"\x89PNG\r\n\x1a\n...."),
        Some(ImageFormat::Png)
    );
    assert_eq!(
        ImageFormat::sniff(b"RIFF\0\0\0\0WEBPVP8 "),
        Some(ImageFormat::WebP)
    );
    assert_eq!(ImageFormat::sniff(b"GIF89a"), None);
    assert_eq!(ImageFormat::sniff(b""), None);
}

/// FR-036 : l'accès coupé pendant que la fiche du jeu arrive, l'image ne
/// part pas, et la demande se retente plus tard.
#[test]
fn no_cover_is_asked_once_internet_access_is_off() {
    let server = hades();
    // Ouvert pour la fiche, coupé avant l'image.
    let asked = std::cell::Cell::new(0);
    let online = || {
        asked.set(asked.get() + 1);
        asked.get() == 1
    };
    assert!(matches!(
        fetch(&client(), &server.base, Shop::Steam, "1145360", &online),
        Err(Error::Cut)
    ));
    assert_eq!(server.request_lines().len(), 1, "seule la fiche du jeu");
    // Coupé avant même la fiche : rien ne part.
    let server = hades();
    assert!(matches!(
        fetch(&client(), &server.base, Shop::Gog, "42", &|| false),
        Err(Error::Cut)
    ));
    assert!(server.request_lines().is_empty());
}
