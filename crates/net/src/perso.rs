//! Build perso (fonction `perso`, éteinte dans les builds publics,
//! docs/perso.md) : la dernière version publiée dans un dépôt GitHub privé et
//! son téléchargement, puis l'envoi des données et des retours dans ce même
//! dépôt. Le dépôt et le jeton viennent d'un fichier posé à la main sur la
//! machine, jamais du code.

use std::time::Duration;

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::{Client, Error};

/// Préfixe des étiquettes du build perso : `perso-<numéro de build>`.
pub const TAG_PREFIX: &str = "perso-";

/// Un exécutable plus gros que ça n'est pas celui de l'app.
const ASSET_LIMIT: u64 = 512 * 1024 * 1024;
const BODY_LIMIT: u64 = 1024 * 1024;
/// Délai d'une lecture ou d'une écriture sur la connexion. L'exécutable et
/// la copie de la base n'ont pas de délai global, qu'une connexion lente
/// dépasserait à chaque essai.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(60);

/// Le dépôt privé, par son adresse dans l'API
/// (`https://api.github.com/repos/<propriétaire>/<nom>`), et le jeton qui le
/// lit.
#[derive(Clone)]
pub struct Repo {
    pub api: String,
    pub token: String,
}

#[derive(Clone, Copy)]
enum Method {
    Post,
    Patch,
}

impl Repo {
    /// Jeton, version de l'API, et délais d'un transfert long.
    fn authorize<B>(&self, request: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        request
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("X-GitHub-Api-Version", "2022-11-28")
            .config()
            .timeout_global(None)
            .timeout_connect(Some(TRANSFER_TIMEOUT))
            .timeout_per_read(Some(TRANSFER_TIMEOUT))
            .timeout_per_write(Some(TRANSFER_TIMEOUT))
            .build()
    }

    fn get(
        &self,
        client: &Client,
        url: &str,
        accept: &str,
    ) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        self.authorize(client.agent.get(url).header("Accept", accept))
    }

    /// Envoie `body` en JSON à `path` (sous l'adresse du dépôt) et rend la
    /// réponse, si son statut est `expected`.
    fn send(
        &self,
        client: &Client,
        method: Method,
        path: &str,
        body: &Value,
        expected: u16,
    ) -> Result<Value, Error> {
        let url = format!("{}{path}", self.api);
        let request = match method {
            Method::Post => client.agent.post(&url),
            Method::Patch => client.agent.patch(&url),
        };
        let mut response = self
            .authorize(request.header("Accept", "application/vnd.github+json"))
            .content_type("application/json")
            .send(body.to_string())?;
        read_json(&mut response, expected)
    }

    fn read(&self, client: &Client, path: &str) -> Result<Value, Error> {
        let url = format!("{}{path}", self.api);
        let mut response = self
            .get(client, &url, "application/vnd.github+json")
            .call()?;
        read_json(&mut response, 200)
    }
}

fn read_json(
    response: &mut ureq::http::Response<ureq::Body>,
    expected: u16,
) -> Result<Value, Error> {
    let status = response.status().as_u16();
    if status != expected {
        return Err(Error::Status(status));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(BODY_LIMIT)
        .read_to_string()?;
    serde_json::from_str(&body).map_err(Error::Body)
}

/// Un champ texte d'une réponse de l'API, par son chemin JSON.
fn field<'a>(value: &'a Value, pointer: &str) -> Result<&'a str, Error> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Body(serde::de::Error::custom(format!("champ {pointer} absent"))))
}

/// Ouvre une issue dans le dépôt privé : un retour écrit depuis l'app.
pub fn open_issue(client: &Client, repo: &Repo, title: &str, body: &str) -> Result<(), Error> {
    repo.send(
        client,
        Method::Post,
        "/issues",
        &json!({ "title": title, "body": body }),
        201,
    )
    .map(drop)
}

/// Un fichier à écrire dans le dépôt privé.
pub struct File {
    /// Chemin dans le dépôt, avec des `/`.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Écrit `files` dans la branche `branch` du dépôt privé, en un seul commit
/// par-dessus le dernier.
pub fn commit_files(
    client: &Client,
    repo: &Repo,
    branch: &str,
    message: &str,
    files: &[File],
) -> Result<(), Error> {
    let head = repo.read(client, &format!("/git/ref/heads/{branch}"))?;
    let parent = field(&head, "/object/sha")?.to_owned();
    let commit = repo.read(client, &format!("/git/commits/{parent}"))?;
    let base_tree = field(&commit, "/tree/sha")?.to_owned();
    let mut tree = Vec::with_capacity(files.len());
    for file in files {
        let content = base64::engine::general_purpose::STANDARD.encode(&file.bytes);
        let blob = repo.send(
            client,
            Method::Post,
            "/git/blobs",
            &json!({ "content": content, "encoding": "base64" }),
            201,
        )?;
        tree.push(json!({
            "path": file.path,
            "mode": "100644",
            "type": "blob",
            "sha": field(&blob, "/sha")?,
        }));
    }
    let tree = repo.send(
        client,
        Method::Post,
        "/git/trees",
        &json!({ "base_tree": base_tree, "tree": tree }),
        201,
    )?;
    let commit = repo.send(
        client,
        Method::Post,
        "/git/commits",
        &json!({ "message": message, "tree": field(&tree, "/sha")?, "parents": [parent] }),
        201,
    )?;
    repo.send(
        client,
        Method::Patch,
        &format!("/git/refs/heads/{branch}"),
        &json!({ "sha": field(&commit, "/sha")? }),
        200,
    )
    .map(drop)
}

const GITHUB_API_REPOS: &str = "https://api.github.com/repos/";

/// Adresse d'un dépôt GitHub dans l'API ; `name` : `propriétaire/nom`.
pub fn github_api(name: &str) -> String {
    format!("{GITHUB_API_REPOS}{name}")
}

impl Repo {
    /// Adresse web d'un fichier de la branche `branch`, que GitHub affiche
    /// comme image dans une issue du même dépôt, même privé, pour qui peut
    /// le lire. `None` hors de GitHub (une API de test).
    pub fn raw_link(&self, branch: &str, path: &str) -> Option<String> {
        let name = self.api.strip_prefix(GITHUB_API_REPOS)?;
        Some(format!(
            "https://github.com/{name}/blob/{branch}/{path}?raw=true"
        ))
    }
}

/// Une version publiée du build perso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub number: u64,
    /// Adresse de l'exécutable dans l'API.
    pub url: String,
    pub sha256: [u8; 32],
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    url: String,
    digest: Option<String>,
}

/// La dernière version publiée. `None` sans version du build perso (aucune
/// version, ou une étiquette d'une autre forme) ou sans exécutable `asset` :
/// rien à installer. Un exécutable sans empreinte lisible est une erreur :
/// rien ne prouverait que le fichier reçu est le bon.
pub fn latest(client: &Client, repo: &Repo, asset: &str) -> Result<Option<Build>, Error> {
    let url = format!("{}/releases/latest", repo.api);
    let mut response = repo
        .get(client, &url, "application/vnd.github+json")
        .call()?;
    match response.status().as_u16() {
        404 => return Ok(None),
        200 => {}
        status => return Err(Error::Status(status)),
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(BODY_LIMIT)
        .read_to_string()?;
    let release: Release = serde_json::from_str(&body).map_err(Error::Body)?;
    let Some(number) = release
        .tag_name
        .strip_prefix(TAG_PREFIX)
        .and_then(|n| n.parse().ok())
    else {
        return Ok(None);
    };
    let Some(found) = release.assets.into_iter().find(|a| a.name == asset) else {
        return Ok(None);
    };
    let sha256 = found
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .and_then(parse_sha256)
        .ok_or(Error::Digest)?;
    Ok(Some(Build {
        number,
        url: found.url,
        sha256,
    }))
}

/// Télécharge l'exécutable de `build` et vérifie son empreinte. GitHub
/// redirige vers son stockage, que le jeton ne suit pas : `ureq` ne renvoie
/// jamais l'en-tête `Authorization` après une redirection.
pub fn download(client: &Client, repo: &Repo, build: &Build) -> Result<Vec<u8>, Error> {
    let mut response = repo
        .get(client, &build.url, "application/octet-stream")
        .call()?;
    if response.status().as_u16() != 200 {
        return Err(Error::Status(response.status().as_u16()));
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(ASSET_LIMIT)
        .read_to_vec()?;
    if !matches(&bytes, &build.sha256) {
        return Err(Error::Digest);
    }
    Ok(bytes)
}

/// `bytes` a l'empreinte `sha256`.
pub fn matches(bytes: &[u8], sha256: &[u8; 32]) -> bool {
    Sha256::digest(bytes).as_slice() == sha256
}

fn parse_sha256(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0; 32];
    for (byte, pair) in out.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests;
