//! Vérification de mise à jour (FR-038) : la dernière version publiée,
//! demandée au relais du projet (contracts/proxy.md), qui la lit chez
//! GitHub à sa place. La requête ne porte ni donnée d'usage ni
//! identifiant : l'adresse, le `User-Agent` du client et, s'il est connu,
//! l'`ETag` de la réponse précédente.

use serde::Deserialize;

use crate::{Error, Relay, read_json};

/// Ce que dit le relais de la dernière version.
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
    tag: Option<String>,
}

/// Demande la dernière version publiée au relais. Bloquant, au plus 30 s.
pub fn latest_release(relay: &Relay, etag: Option<&str>) -> Result<Fetched, Error> {
    let mut request = relay
        .get("v1/release/latest")
        .header("Accept", "application/json");
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call()?;
    match response.status().as_u16() {
        304 => Ok(Fetched::NotModified),
        200 => {
            let etag = response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let release: Release = read_json(&mut response)?;
            Ok(match release.tag {
                Some(tag) => Fetched::Latest { tag, etag },
                None => Fetched::NoRelease,
            })
        }
        status => Err(Error::Status(status)),
    }
}

#[cfg(test)]
mod tests;
