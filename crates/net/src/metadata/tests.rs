use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;

use super::*;

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];

fn client() -> Client {
    Client::with_proxy(None)
}

/// Un serveur local : chaque requête reçoit la réponse de la première route
/// dont le chemin commence par le sien, sinon 404. Rend l'adresse et les
/// lignes de requête reçues.
struct Server {
    base: String,
    requests: mpsc::Receiver<Vec<String>>,
}

impl Server {
    fn start(routes: Vec<(&'static str, Vec<u8>)>) -> Server {
        Server::routed(|_| routes)
    }

    /// Des routes qui citent l'adresse du serveur.
    fn routed(routes: impl FnOnce(&str) -> Vec<(&'static str, Vec<u8>)>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes = routes(&base);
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
                    .find(|(prefix, _)| path.starts_with(prefix))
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

    fn endpoints(&self) -> Endpoints {
        Endpoints::under(&format!("{}/", self.base))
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

/// `%7B` → `{` ; assez pour un paramètre que l'on a soi-même encodé.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn bare(status: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

const HADES: &str = r#"{"response":{"store_items":[{"item_type":0,"id":1145360,"success":1,
    "name":"Hades","assets":{"asset_url_format":"steam/apps/1145360/${FILENAME}?t=1758127023",
    "library_capsule":"library_600x900.jpg","library_capsule_2x":"library_600x900_2x.jpg"}}]}}"#;

#[test]
fn a_steam_game_brings_its_name_and_its_library_capsule() {
    let server = Server::start(vec![
        ("/steam/items", json(HADES)),
        (
            "/steam/assets/steam/apps/1145360/library_600x900.jpg",
            ok("image/jpeg", JPEG),
        ),
    ]);
    let fetched = steam(&client(), &server.endpoints(), "1145360", &|| true).unwrap();
    assert_eq!(
        fetched,
        Fetched::Found(Metadata {
            official_name: Some("Hades".into()),
            cover: Some(Cover {
                bytes: JPEG.to_vec(),
                format: ImageFormat::Jpeg,
            }),
        })
    );
    let lines = server.request_lines();
    assert_eq!(lines.len(), 2);
    // FR-034 : l'identifiant du jeu, et rien d'autre qu'un pays fixe.
    let (path, query) = lines[0].split(' ').nth(1).unwrap().split_once('?').unwrap();
    assert_eq!(path, "/steam/items");
    let input = query.strip_prefix("input_json=").expect("seul paramètre");
    let input: serde_json::Value = serde_json::from_str(&percent_decode(input)).unwrap();
    assert_eq!(
        input,
        serde_json::json!({
            "ids": [{ "appid": 1145360 }],
            "context": { "country_code": "US" },
            "data_request": { "include_assets": true },
        })
    );
    assert_eq!(
        lines[1],
        "GET /steam/assets/steam/apps/1145360/library_600x900.jpg?t=1758127023 HTTP/1.1"
    );
}

#[test]
fn an_app_steam_does_not_know_is_unknown() {
    let server = Server::start(vec![(
        "/steam/items",
        json(r#"{"response":{"store_items":[{"id":7,"success":2}]}}"#),
    )]);
    assert_eq!(
        steam(&client(), &server.endpoints(), "7", &|| true).unwrap(),
        Fetched::Unknown
    );
}

#[test]
fn a_missing_steam_api_is_an_error_to_retry() {
    let server = Server::start(vec![]);
    assert!(matches!(
        steam(&client(), &server.endpoints(), "7", &|| true),
        Err(Error::Status(404))
    ));
}

#[test]
fn an_empty_steam_answer_is_an_error_to_retry() {
    let server = Server::start(vec![("/steam/items", json(r#"{"response":{}}"#))]);
    assert!(matches!(
        steam(&client(), &server.endpoints(), "7", &|| true),
        Err(Error::Empty)
    ));
}

#[test]
fn a_game_without_capsule_keeps_its_name() {
    let server = Server::start(vec![(
        "/steam/items",
        json(
            r#"{"response":{"store_items":[{"success":1,"name":"Brume","assets":{"asset_url_format":"steam/apps/9/${FILENAME}"}}]}}"#,
        ),
    )]);
    assert_eq!(
        steam(&client(), &server.endpoints(), "9", &|| true).unwrap(),
        Fetched::Found(Metadata {
            official_name: Some("Brume".into()),
            cover: None,
        })
    );
}

#[test]
fn something_that_is_not_an_image_is_no_cover() {
    let server = Server::start(vec![
        ("/steam/items", json(HADES)),
        (
            "/steam/assets/",
            ok("text/html", b"<html>maintenance</html>"),
        ),
    ]);
    let Fetched::Found(found) = steam(&client(), &server.endpoints(), "1145360", &|| true).unwrap()
    else {
        panic!("jeu connu");
    };
    assert_eq!(found.cover, None);
}

#[test]
fn a_cover_refused_by_the_server_is_an_error_to_retry() {
    let server = Server::start(vec![
        ("/steam/items", json(HADES)),
        ("/steam/assets/", bare("503 Service Unavailable")),
    ]);
    assert!(matches!(
        steam(&client(), &server.endpoints(), "1145360", &|| true),
        Err(Error::Status(503))
    ));
}

#[test]
fn an_id_that_is_not_a_number_never_reaches_the_network() {
    let server = Server::start(vec![]);
    for id in ["", "12a", "1/../2", "-3", "99999999999999999999999"] {
        assert_eq!(
            steam(&client(), &server.endpoints(), id, &|| true).unwrap(),
            Fetched::Unknown
        );
        assert_eq!(
            gog(&client(), &server.endpoints(), id, &|| true).unwrap(),
            Fetched::Unknown
        );
    }
    assert!(server.request_lines().is_empty());
}

#[test]
fn a_gog_game_brings_its_title_and_its_box_art() {
    let server = Server::routed(|base| {
        let body = format!(
            r#"{{"_links":{{"self":{{"href":"x"}},"boxArtImage":{{"href":"{base}/images/box.jpg"}}}},
                "_embedded":{{"product":{{"id":1207658924,"title":"The Witcher: Enhanced Edition"}}}}}}"#
        );
        vec![
            ("/gog/games/1207658924", json(&body)),
            ("/images/box.jpg", ok("image/jpeg", JPEG)),
        ]
    });
    assert_eq!(
        gog(&client(), &server.endpoints(), "1207658924", &|| true).unwrap(),
        Fetched::Found(Metadata {
            official_name: Some("The Witcher: Enhanced Edition".into()),
            cover: Some(Cover {
                bytes: JPEG.to_vec(),
                format: ImageFormat::Jpeg,
            }),
        })
    );
    assert_eq!(
        server.request_lines(),
        [
            "GET /gog/games/1207658924 HTTP/1.1",
            "GET /images/box.jpg HTTP/1.1"
        ]
    );
}

#[test]
fn a_gog_game_without_box_art_keeps_its_title() {
    let server = Server::start(vec![(
        "/gog/games/3",
        json(r#"{"_links":{},"_embedded":{"product":{"title":"Brume"}}}"#),
    )]);
    assert_eq!(
        gog(&client(), &server.endpoints(), "3", &|| true).unwrap(),
        Fetched::Found(Metadata {
            official_name: Some("Brume".into()),
            cover: None,
        })
    );
}

#[test]
fn a_game_gog_does_not_know_is_unknown() {
    let server = Server::start(vec![]);
    assert_eq!(
        gog(&client(), &server.endpoints(), "42", &|| true).unwrap(),
        Fetched::Unknown
    );
    assert_eq!(server.request_lines(), ["GET /gog/games/42 HTTP/1.1"]);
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
    let server = Server::start(vec![
        ("/steam/items", json(HADES)),
        (
            "/steam/assets/steam/apps/1145360/library_600x900.jpg",
            ok("image/jpeg", JPEG),
        ),
    ]);
    // Ouvert pour la fiche, coupé avant l'image.
    let asked = std::cell::Cell::new(0);
    let online = || {
        asked.set(asked.get() + 1);
        asked.get() == 1
    };
    assert!(matches!(
        steam(&client(), &server.endpoints(), "1145360", &online),
        Err(Error::Cut)
    ));
    assert_eq!(server.request_lines().len(), 1, "seule la fiche du jeu");
    // Coupé avant même la fiche : rien ne part.
    let server = Server::start(vec![("/gog/games/42", json("{}"))]);
    assert!(matches!(
        gog(&client(), &server.endpoints(), "42", &|| false),
        Err(Error::Cut)
    ));
    assert!(server.request_lines().is_empty());
}
