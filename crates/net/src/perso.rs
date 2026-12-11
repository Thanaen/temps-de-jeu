//! Build perso (fonction `perso`, éteinte dans les builds publics,
//! docs/perso.md) : la dernière version publiée dans un dépôt GitHub privé,
//! et son téléchargement. Le dépôt et le jeton viennent d'un fichier posé à
//! la main sur la machine, jamais du code.

use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use crate::{Client, Error};

/// Préfixe des étiquettes du build perso : `perso-<numéro de build>`.
pub const TAG_PREFIX: &str = "perso-";

/// Un exécutable plus gros que ça n'est pas celui de l'app.
const ASSET_LIMIT: u64 = 512 * 1024 * 1024;
const BODY_LIMIT: u64 = 1024 * 1024;
/// Le téléchargement de l'exécutable n'a pas de délai global, qu'une
/// connexion lente dépasserait à chaque essai : seulement un délai entre deux
/// lectures.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// Le dépôt privé, par son adresse dans l'API
/// (`https://api.github.com/repos/<propriétaire>/<nom>`), et le jeton qui le
/// lit.
#[derive(Clone)]
pub struct Repo {
    pub api: String,
    pub token: String,
}

impl Repo {
    fn get(
        &self,
        client: &Client,
        url: &str,
        accept: &str,
    ) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        client
            .agent
            .get(url)
            .header("Accept", accept)
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("X-GitHub-Api-Version", "2022-11-28")
    }
}

/// Adresse d'un dépôt GitHub dans l'API ; `name` : `propriétaire/nom`.
pub fn github_api(name: &str) -> String {
    format!("https://api.github.com/repos/{name}")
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
        .config()
        .timeout_global(None)
        .timeout_per_read(Some(READ_TIMEOUT))
        .build()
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
