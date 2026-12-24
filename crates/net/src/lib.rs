//! Accès réseau de Temps de Jeu (research.md R11) : un client HTTP, que seul
//! l'agent appelle, et seulement si « Accès à Internet » est actif (FR-036).
//! Toutes les requêtes vont au relais du projet (contracts/proxy.md) : Steam
//! et GOG ne voient jamais l'adresse IP de l'utilisateur. Seuls les fichiers
//! d'une mise à jour ([`releases`]) viennent de GitHub, où le relais renvoie.
//! Le build perso du mainteneur (fonction `perso`, éteinte par défaut) parle
//! aussi à son dépôt privé.

use std::fmt;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::de::DeserializeOwned;

pub mod metadata;
#[cfg(feature = "perso")]
pub mod perso;
pub mod releases;
pub mod update;

#[cfg(test)]
mod fake_relay;

/// Le même pour toutes les installations, sans version : rien dans la
/// requête ne distingue une installation d'une autre.
const USER_AGENT: &str = "temps-de-jeu";

/// Le relais du projet, par lequel passent toutes les requêtes.
pub const RELAY: &str = "https://temps-de-jeu.thanaen.dev/";

/// Remplace [`RELAY`] dans un build de débogage : les tests de l'app
/// pointent ainsi l'agent vers une adresse locale.
pub const RELAY_ENV: &str = "TDJ_RELAY_URL";

const TIMEOUT: Duration = Duration::from_secs(30);

/// Une réponse JSON du relais plus longue que ça n'est pas la bonne.
const JSON_LIMIT: u64 = 64 * 1024;

/// Le relais du projet (contracts/proxy.md) et le client qui lui parle,
/// créé à la première requête : coupé, l'accès à Internet ne lit pas même
/// les certificats du système.
pub struct Relay {
    /// Finit toujours par `/`.
    base: String,
    client: OnceLock<Client>,
}

impl Relay {
    /// [`RELAY`], ou l'adresse de [`RELAY_ENV`] dans un build de débogage.
    pub fn new() -> Relay {
        Relay::at(relay_address(), OnceLock::new())
    }

    fn at(mut base: String, client: OnceLock<Client>) -> Relay {
        if !base.ends_with('/') {
            base.push('/');
        }
        Relay { base, client }
    }

    /// Une requête GET au chemin `path` du relais (sans `/` en tête).
    fn get(&self, path: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        let client = self
            .client
            .get_or_init(|| Client::build(ureq::Proxy::try_from_env(), false));
        client.agent.get(format!("{}{path}", self.base))
    }
}

fn relay_address() -> String {
    std::env::var(RELAY_ENV)
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .unwrap_or_else(|| RELAY.to_owned())
}

impl Default for Relay {
    fn default() -> Relay {
        Relay::new()
    }
}

/// Le corps JSON d'une réponse du relais.
fn read_json<T: DeserializeOwned>(
    response: &mut ureq::http::Response<ureq::Body>,
) -> Result<T, Error> {
    let body = response
        .body_mut()
        .with_config()
        .limit(JSON_LIMIT)
        .read_to_string()?;
    serde_json::from_str(&body).map_err(Error::Body)
}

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
    /// s'il est défini, et suit les redirections.
    pub fn new() -> Client {
        Client::with_proxy(ureq::Proxy::try_from_env())
    }

    fn with_proxy(proxy: Option<ureq::Proxy>) -> Client {
        Client::build(proxy, true)
    }

    /// `follow_redirects` est faux pour les demandes sur les jeux : une
    /// redirection vers Steam ou GOG leur montrerait l'adresse IP (FR-034).
    /// Seuls les fichiers d'une mise à jour les suivent (`releases.rs`).
    fn build(proxy: Option<ureq::Proxy>, follow_redirects: bool) -> Client {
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
        let mut config = ureq::Agent::config_builder()
            .tls_config(tls)
            .proxy(proxy)
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent(USER_AGENT);
        if !follow_redirects {
            config = config.max_redirects(0);
        }
        Client {
            agent: config.build().into(),
        }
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
    /// Fichier reçu impossible à écrire.
    Write(std::io::Error),
    /// L'accès à Internet a été coupé (FR-036) : la requête suivante n'est
    /// pas partie, ou le téléchargement s'est arrêté en route.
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
            Error::Write(e) => write!(f, "écriture du fichier reçu : {e}"),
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
