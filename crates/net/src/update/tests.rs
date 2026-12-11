use super::*;
use crate::fake_relay::{Server, bare, response};

const LATEST: &str = "/v1/release/latest";

/// Le relais ne sert que `answer`, à la dernière version.
fn serve(answer: Vec<u8>) -> Server {
    Server::start(vec![(LATEST, answer)])
}

fn ok(body: &str, etag: &str) -> Vec<u8> {
    response(
        "200 OK",
        &[("Content-Type", "application/json"), ("ETag", etag)],
        body.as_bytes(),
    )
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
    let server = serve(ok(body, "\"abc\""));
    let fetched = latest_release(&server.relay(), None).unwrap();
    assert_eq!(
        fetched,
        Fetched::Latest {
            tag: "v1.2.0".to_owned(),
            etag: Some("\"abc\"".to_owned()),
        }
    );
    assert_eq!(server.request_lines(), ["GET /v1/release/latest HTTP/1.1"]);
}

/// FR-038 : rien qui identifie la personne ou l'installation, pas même la
/// version de l'app.
#[test]
fn the_request_carries_nothing_about_the_user() {
    let server = serve(bare("304 Not Modified"));
    assert_eq!(
        latest_release(&server.relay(), Some("\"abc\"")).unwrap(),
        Fetched::NotModified
    );
    let request = server.requests().remove(0);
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
    let server = serve(ok(r#"{"tag":null}"#, "\"x\""));
    assert_eq!(
        latest_release(&server.relay(), None).unwrap(),
        Fetched::NoRelease
    );
}

/// Un relais absent ou en panne n'est jamais « aucune version publiée ».
#[test]
fn a_refusal_is_an_error() {
    for (status, code) in [("404 Not Found", 404), ("502 Bad Gateway", 502)] {
        let server = serve(bare(status));
        assert!(matches!(
            latest_release(&server.relay(), None),
            Err(Error::Status(s)) if s == code
        ));
    }
}

#[test]
fn an_unreadable_body_is_an_error() {
    let server = serve(ok("<html>", "\"x\""));
    assert!(matches!(
        latest_release(&server.relay(), None),
        Err(Error::Body(_))
    ));
}
