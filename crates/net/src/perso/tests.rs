use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;

use super::*;

/// Sans proxy : les serveurs de test sont locaux.
fn client() -> Client {
    Client::with_proxy(None)
}

/// Un serveur local, à l'adresse `host`, qui sert `response` à une seule
/// requête et rend les lignes d'en-tête reçues.
fn serve(host: &str, response: Vec<u8>) -> (String, mpsc::Receiver<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{host}:{}", listener.local_addr().unwrap().port());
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
        stream.write_all(&response).unwrap();
        let _ = sent.send(request);
    });
    (base, received)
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

fn bare(status: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

fn repo(api: String) -> Repo {
    Repo {
        api,
        token: "jeton-secret".to_owned(),
    }
}

const EXE: &str = "temps-de-jeu.exe";

fn release(tag: &str, digest: Option<&str>) -> Vec<u8> {
    let digest = digest.map_or("null".to_owned(), |d| format!("\"{d}\""));
    let body = format!(
        r#"{{"tag_name":"{tag}","assets":[
            {{"name":"notes.txt","url":"https://api.example/assets/1","digest":null}},
            {{"name":"{EXE}","url":"https://api.example/assets/2","digest":{digest}}}
        ]}}"#
    );
    ok("application/json", body.as_bytes())
}

const DIGEST: &str = "sha256:00112233445566778899AABBCCDDEEFF00112233445566778899aabbccddeeff";

#[test]
fn the_latest_build_with_its_executable_and_digest() {
    let (base, request) = serve("127.0.0.1", release("perso-42", Some(DIGEST)));
    let build = latest(&client(), &repo(base), EXE).unwrap().unwrap();
    assert_eq!(build.number, 42);
    assert_eq!(build.url, "https://api.example/assets/2");
    assert_eq!(build.sha256[..4], [0x00, 0x11, 0x22, 0x33]);
    assert_eq!(build.sha256[31], 0xff);
    let request = request.recv().unwrap();
    assert_eq!(request[0], "GET /releases/latest HTTP/1.1");
    assert!(request.contains(&"authorization: Bearer jeton-secret".to_owned()));
}

#[test]
fn no_release_is_no_build() {
    let (base, _request) = serve("127.0.0.1", bare("404 Not Found"));
    assert_eq!(latest(&client(), &repo(base), EXE).unwrap(), None);
}

#[test]
fn a_release_of_another_kind_is_no_build() {
    let (base, _request) = serve("127.0.0.1", release("v1.0.0", Some(DIGEST)));
    assert_eq!(latest(&client(), &repo(base), EXE).unwrap(), None);
}

#[test]
fn a_release_without_the_executable_is_no_build() {
    let (base, _request) = serve("127.0.0.1", release("perso-3", Some(DIGEST)));
    assert_eq!(latest(&client(), &repo(base), "autre.exe").unwrap(), None);
}

#[test]
fn an_executable_without_a_readable_sha256_is_refused() {
    for digest in [None, Some("sha512:abcd"), Some("sha256:abcd")] {
        let (base, _request) = serve("127.0.0.1", release("perso-3", digest));
        assert!(matches!(
            latest(&client(), &repo(base), EXE),
            Err(Error::Digest)
        ));
    }
}

#[test]
fn a_refused_token_is_an_error() {
    let (base, _request) = serve("127.0.0.1", bare("401 Unauthorized"));
    assert!(matches!(
        latest(&client(), &repo(base), EXE),
        Err(Error::Status(401))
    ));
}

fn build(url: String, body: &[u8]) -> Build {
    Build {
        number: 7,
        url,
        sha256: Sha256::digest(body).into(),
    }
}

#[test]
fn the_download_matches_its_digest() {
    let exe = b"MZ nouvelle version".to_vec();
    let (base, request) = serve("127.0.0.1", ok("application/octet-stream", &exe));
    let got = download(
        &client(),
        &repo(String::new()),
        &build(format!("{base}/a/2"), &exe),
    );
    assert_eq!(got.unwrap(), exe);
    let request = request.recv().unwrap();
    assert!(request.contains(&"accept: application/octet-stream".to_owned()));
}

#[test]
fn a_download_with_another_digest_is_refused() {
    let (base, _request) = serve("127.0.0.1", ok("application/octet-stream", b"autre chose"));
    let expected = build(format!("{base}/a/2"), b"MZ nouvelle version");
    assert!(matches!(
        download(&client(), &repo(String::new()), &expected),
        Err(Error::Digest)
    ));
}

/// GitHub redirige le téléchargement vers son stockage : le jeton ne doit
/// pas l'y suivre.
#[test]
fn the_token_does_not_follow_a_redirect_to_another_host() {
    let exe = b"MZ".to_vec();
    let (storage, stored) = serve("localhost", ok("application/octet-stream", &exe));
    let redirect = format!(
        "HTTP/1.1 302 Found\r\nLocation: {storage}/objet?signature=x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .into_bytes();
    let (api, asked) = serve("127.0.0.1", redirect);
    let got = download(
        &client(),
        &repo(String::new()),
        &build(format!("{api}/a/2"), &exe),
    );
    assert_eq!(got.unwrap(), exe);
    assert!(
        asked
            .recv()
            .unwrap()
            .iter()
            .any(|line| line.starts_with("authorization:"))
    );
    assert!(
        !stored
            .recv()
            .unwrap()
            .iter()
            .any(|line| line.starts_with("authorization:"))
    );
}
