//! Vérification de mise à jour (FR-038, research.md R11) : la dernière
//! version publiée sur GitHub Releases. La requête ne porte ni donnée
//! d'usage ni identifiant : l'URL publique, un `User-Agent` sans version et,
//! s'il est connu, l'`ETag` de la réponse précédente.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

/// La dernière version publiée de l'app.
pub const LATEST_RELEASE: &str =
    "https://api.github.com/repos/Thanaen/temps-de-jeu/releases/latest";

/// Remplace [`LATEST_RELEASE`] : les tests de l'app pointent ainsi l'agent
/// vers un serveur local plutôt que vers GitHub.
pub const URL_ENV: &str = "TDJ_UPDATE_URL";

/// Demandé par GitHub ; le même pour toutes les installations.
const USER_AGENT: &str = "temps-de-jeu";

/// Une réponse plus longue que ça n'est pas une version publiée.
const BODY_LIMIT: u64 = 1024 * 1024;

const TIMEOUT: Duration = Duration::from_secs(30);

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
pub fn latest_release(url: &str, etag: Option<&str>) -> Result<Fetched, ureq::Error> {
    // `ring` n'a pas l'échange de clés post-quantique ; sans enjeu pour lire
    // une version publique, et `aws-lc-rs` demanderait CMake et un second
    // moteur TLS dans l'exécutable.
    #[expect(deprecated, reason = "ring, déjà compilé pour GPUI")]
    let provider = rustls::crypto::ring::default_provider();
    // Un certificat illisible du système est ignoré, les autres servent.
    let roots: Vec<_> = rustls_native_certs::load_native_certs()
        .certs
        .into_iter()
        .map(|der| ureq::tls::Certificate::from_der(der.as_ref()).to_owned())
        .collect();
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .root_certs(ureq::tls::RootCerts::new_with_certs(&roots))
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .build()
        .into();
    let mut request = agent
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
            let release: Release = serde_json::from_str(&body)
                .map_err(|e| ureq::Error::Io(std::io::Error::other(e)))?;
            Ok(Fetched::Latest {
                tag: release.tag_name,
                etag,
            })
        }
        status => Err(ureq::Error::StatusCode(status)),
    }
}

/// La version d'une étiquette de GitHub (`v1.2.0` → `1.2.0`), si elle est
/// plus récente que `current`. Une étiquette illisible n'est jamais plus
/// récente.
pub fn newer(current: &str, tag: &str) -> Option<String> {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    (numbers(version)? > numbers(current)?).then(|| version.to_owned())
}

/// `majeur.mineur.correctif`, les nombres manquants à zéro ; une
/// pré-version (`-beta`) ou des métadonnées (`+abc`) ne comptent pas.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut out = [0; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        match parts.next() {
            Some(part) => *slot = part.parse().ok()?,
            None if i > 0 => break,
            None => return None,
        }
    }
    parts.next().is_none().then_some(out)
}

#[cfg(test)]
mod tests;
