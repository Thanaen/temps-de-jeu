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

/// Un serveur local qui sert `responses` à autant de requêtes, l'une après
/// l'autre, et rend pour chacune sa première ligne et son corps.
fn serve_many(responses: Vec<Vec<u8>>) -> (String, mpsc::Receiver<(String, String)>) {
    use std::io::Read as _;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (sent, received) = mpsc::channel();
    thread::spawn(move || {
        for response in responses {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut first, mut length) = (String::new(), 0);
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let line = line.trim_end().to_ascii_lowercase();
                if line.is_empty() {
                    break;
                }
                if let Some(n) = line.strip_prefix("content-length: ") {
                    length = n.parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let mut stream = stream;
            stream.write_all(&response).unwrap();
            let _ = sent.send((
                first.trim_end().to_owned(),
                String::from_utf8(body).unwrap(),
            ));
        }
    });
    (base, received)
}

fn created(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[test]
fn files_are_written_in_one_commit_on_top_of_the_branch() {
    let (base, requests) = serve_many(vec![
        ok("application/json", br#"{"object":{"sha":"parent"}}"#),
        ok("application/json", br#"{"tree":{"sha":"arbre"}}"#),
        created(r#"{"sha":"blob1"}"#),
        created(r#"{"sha":"blob2"}"#),
        created(r#"{"sha":"nouvel-arbre"}"#),
        created(r#"{"sha":"commit"}"#),
        ok("application/json", br#"{"object":{"sha":"commit"}}"#),
    ]);
    let files = [
        File {
            path: "donnees/base.sqlite3".to_owned(),
            bytes: b"SQLite".to_vec(),
        },
        File {
            path: "donnees/infos.json".to_owned(),
            bytes: b"{}".to_vec(),
        },
    ];
    commit_files(&client(), &repo(base), "main", "Données du jour", &files).unwrap();
    let requests: Vec<_> = requests.iter().take(7).collect();
    let lines: Vec<_> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(
        lines,
        [
            "GET /git/ref/heads/main HTTP/1.1",
            "GET /git/commits/parent HTTP/1.1",
            "POST /git/blobs HTTP/1.1",
            "POST /git/blobs HTTP/1.1",
            "POST /git/trees HTTP/1.1",
            "POST /git/commits HTTP/1.1",
            "PATCH /git/refs/heads/main HTTP/1.1",
        ]
    );
    let blob: serde_json::Value = serde_json::from_str(&requests[2].1).unwrap();
    assert_eq!(blob["content"], "U1FMaXRl");
    let tree: serde_json::Value = serde_json::from_str(&requests[4].1).unwrap();
    assert_eq!(tree["base_tree"], "arbre");
    assert_eq!(tree["tree"][1]["path"], "donnees/infos.json");
    assert_eq!(tree["tree"][1]["sha"], "blob2");
    let commit: serde_json::Value = serde_json::from_str(&requests[5].1).unwrap();
    assert_eq!(commit["parents"][0], "parent");
    let moved: serde_json::Value = serde_json::from_str(&requests[6].1).unwrap();
    assert_eq!(moved["sha"], "commit");
}

#[test]
fn a_refused_step_stops_the_commit() {
    let (base, requests) = serve_many(vec![bare("404 Not Found")]);
    let files = [File {
        path: "a".to_owned(),
        bytes: Vec::new(),
    }];
    assert!(matches!(
        commit_files(&client(), &repo(base), "main", "m", &files),
        Err(Error::Status(404))
    ));
    assert_eq!(requests.iter().count(), 1);
}

#[test]
fn feedback_becomes_an_issue() {
    let (base, requests) = serve_many(vec![created(r#"{"number":1}"#)]);
    open_issue(&client(), &repo(base), "Retour", "Le graphe saute.").unwrap();
    let (line, body) = requests.recv().unwrap();
    assert_eq!(line, "POST /issues HTTP/1.1");
    let body: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["title"], "Retour");
    assert_eq!(body["body"], "Le graphe saute.");
}

#[test]
fn a_file_link_points_to_the_repository_on_github() {
    let github = repo(github_api("moi/prive"));
    assert_eq!(
        github.raw_link("main", "retours/7/1.png").as_deref(),
        Some("https://github.com/moi/prive/blob/main/retours/7/1.png?raw=true")
    );
    assert_eq!(
        repo("http://127.0.0.1:9/repos/x/y".to_owned()).raw_link("main", "a"),
        None
    );
}
