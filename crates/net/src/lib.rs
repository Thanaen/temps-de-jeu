//! Accès réseau de Temps de Jeu (research.md R11) : un client HTTP, que seul
//! l'agent appelle, et seulement si « Accès à Internet » est actif (FR-036).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

pub mod metadata;
#[cfg(feature = "perso")]
pub mod perso;
pub mod update;

/// Demandé par GitHub ; le même pour toutes les installations, sans version.
const USER_AGENT: &str = "temps-de-jeu";

const TIMEOUT: Duration = Duration::from_secs(30);

/// Client HTTP bloquant. TLS par `rustls` avec `ring`, déjà compilé pour
/// GPUI (`aws-lc-rs` demanderait CMake), et les certificats racines du
/// système, comme GPUI : un proxy d'entreprise qui inspecte TLS y a son
/// autorité.
#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
}

impl Client {
    /// Passe par le proxy de `HTTPS_PROXY` (ou `ALL_PROXY`, `HTTP_PROXY`)
    /// s'il est défini.
    pub fn new() -> Client {
        Client::with_proxy(ureq::Proxy::try_from_env())
    }

    fn with_proxy(proxy: Option<ureq::Proxy>) -> Client {
        // `ring` n'a pas l'échange de clés post-quantique : sans enjeu pour
        // ce que l'app demande, des données publiques.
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
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .proxy(proxy)
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build()
            .into();
        Client { agent }
    }
}

impl Default for Client {
    fn default() -> Client {
        Client::new()
    }
}

#[derive(Debug)]
pub enum Error {
    /// Connexion, TLS, délai dépassé ou réponse coupée.
    Http(ureq::Error),
    /// Statut HTTP inattendu.
    Status(u16),
    /// Réponse illisible.
    Body(serde_json::Error),
    /// Réponse lisible mais vide : la demande a sans doute été refusée.
    Empty,
    /// L'accès à Internet a été coupé entre deux requêtes (FR-036) : la
    /// suivante n'est pas partie.
    Cut,
    /// Empreinte absente, illisible, ou différente de celle du fichier reçu
    /// (build perso).
    Digest,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(e) => write!(f, "requête : {e}"),
            Error::Status(status) => write!(f, "réponse HTTP {status}"),
            Error::Body(e) => write!(f, "réponse illisible : {e}"),
            Error::Empty => f.write_str("réponse vide"),
            Error::Cut => f.write_str("accès à Internet coupé"),
            Error::Digest => f.write_str("empreinte absente ou différente"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error::Http(e)
    }
}
