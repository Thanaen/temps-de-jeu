//! Vérification de mise à jour (FR-038) : la dernière version publiée sur
//! GitHub Releases. La requête ne porte ni donnée d'usage ni identifiant :
//! l'URL publique, le `User-Agent` du client et, s'il est connu, l'`ETag`
//! de la réponse précédente.

use serde::Deserialize;

use crate::{Client, Error};

/// La dernière version publiée de l'app.
pub const LATEST_RELEASE: &str =
    "https://api.github.com/repos/Thanaen/temps-de-jeu/releases/latest";

/// Remplace [`LATEST_RELEASE`] dans un build de débogage : les tests de
/// l'app pointent ainsi l'agent vers une adresse locale plutôt que vers
/// GitHub.
pub const URL_ENV: &str = "TDJ_UPDATE_URL";

/// Une réponse plus longue que ça n'est pas une version publiée.
const BODY_LIMIT: u64 = 1024 * 1024;

/// Ce que dit GitHub de la dernière version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// Rien de neuf depuis la réponse qui portait cet `ETag`.
    NotModified,
    /// La dernière version publiée, et l'`ETag` à renvoyer la prochaine fois.
    Latest { tag: String, etag: Option<String> },
    /// Aucune version publiée.
    NoRelease,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// Demande la dernière version publiée à `url`. Bloquant, au plus 30 s.
pub fn latest_release(client: &Client, url: &str, etag: Option<&str>) -> Result<Fetched, Error> {
    let mut request = client
        .agent
        .get(url)
        .header("Accept", "application/vnd.github+json");
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call()?;
    match response.status().as_u16() {
        304 => Ok(Fetched::NotModified),
        404 => Ok(Fetched::NoRelease),
        200 => {
            let etag = response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let body = response
                .body_mut()
                .with_config()
                .limit(BODY_LIMIT)
                .read_to_string()?;
            let release: Release = serde_json::from_str(&body).map_err(Error::Body)?;
            Ok(Fetched::Latest {
                tag: release.tag_name,
                etag,
            })
        }
        status => Err(Error::Status(status)),
    }
}

#[cfg(test)]
mod tests;
