//! Jaquette et nom officiel d'un jeu (FR-034, research.md R11) : l'API
//! publique de la boutique Steam et celle des produits GOG, sans clé ni
//! compte. Chaque requête ne porte que l'identifiant du jeu dans sa
//! boutique ; la demande à Steam y ajoute un pays fixe, « US », sans quoi
//! elle ne rend rien.

use serde::Deserialize;

use crate::{Client, Error};

/// Les adresses des boutiques ; les tests les remplacent par un serveur
/// local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// `GetItems` de l'API de la boutique Steam.
    pub steam_items: String,
    /// Préfixe des images de la boutique Steam.
    pub steam_assets: String,
    /// Fiche d'un jeu dans l'API GOG, sans l'identifiant.
    pub gog_games: String,
}

/// Remplace les adresses publiques dans un build de débogage : les tests de
/// l'app pointent ainsi l'agent vers une adresse locale (voir
/// [`Endpoints::under`]).
pub const URL_ENV: &str = "TDJ_METADATA_URL";

impl Endpoints {
    /// Les adresses publiques, ou celles de [`URL_ENV`] dans un build de
    /// débogage.
    pub fn from_env() -> Endpoints {
        std::env::var(URL_ENV)
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .map_or_else(Endpoints::public, |base| Endpoints::under(&base))
    }

    /// Les trois adresses sous `base`, qui finit par `/`.
    pub fn under(base: &str) -> Endpoints {
        Endpoints {
            steam_items: format!("{base}steam/items"),
            steam_assets: format!("{base}steam/assets/"),
            gog_games: format!("{base}gog/games/"),
        }
    }

    pub fn public() -> Endpoints {
        Endpoints {
            steam_items: "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/".into(),
            steam_assets: "https://shared.steamstatic.com/store_item_assets/".into(),
            gog_games: "https://api.gog.com/v2/games/".into(),
        }
    }
}

/// Une réponse plus longue que ça n'est pas une fiche de jeu.
const JSON_LIMIT: u64 = 4 * 1024 * 1024;
/// Une jaquette de 300 × 450 pèse quelques dizaines de Kio.
const IMAGE_LIMIT: u64 = 8 * 1024 * 1024;

/// Ce que la boutique dit du jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// Le jeu est connu ; il peut n'avoir ni nom ni jaquette.
    Found(Metadata),
    /// La boutique ne connaît pas cet identifiant : inutile de redemander.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub official_name: Option<String>,
    pub cover: Option<Cover>,
}

/// Une image JPEG, PNG ou WebP, reconnue à ses premiers octets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub bytes: Vec<u8>,
    pub format: ImageFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Jpeg,
    Png,
    WebP,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Png => "png",
            ImageFormat::WebP => "webp",
        }
    }

    fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(ImageFormat::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(ImageFormat::Png)
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(ImageFormat::WebP)
        } else {
            None
        }
    }
}

/// Un identifiant de boutique, qui n'est qu'une suite de chiffres pour Steam
/// comme pour GOG ; tout autre texte n'entre pas dans une adresse.
fn numeric(id: &str) -> Option<u64> {
    id.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| id.parse().ok())
        .flatten()
}

#[derive(Deserialize)]
struct SteamItems {
    response: SteamResponse,
}

#[derive(Deserialize)]
struct SteamResponse {
    #[serde(default)]
    store_items: Vec<SteamItem>,
}

#[derive(Deserialize)]
struct SteamItem {
    #[serde(default)]
    success: u8,
    name: Option<String>,
    assets: Option<SteamAssets>,
}

#[derive(Deserialize)]
struct SteamAssets {
    asset_url_format: Option<String>,
    /// 300 × 450 : assez pour la fiche, quatre fois moins lourd que `_2x`.
    library_capsule: Option<String>,
}

/// Le jeu Steam `appid`, sa jaquette de bibliothèque (300 × 450). `online`
/// est relu avant chaque requête : l'accès coupé entre-temps, rien ne part.
pub fn steam(
    client: &Client,
    endpoints: &Endpoints,
    appid: &str,
    online: &dyn Fn() -> bool,
) -> Result<Fetched, Error> {
    let Some(appid) = numeric(appid) else {
        return Ok(Fetched::Unknown);
    };
    if !online() {
        return Err(Error::Cut);
    }
    let input = serde_json::json!({
        "ids": [{ "appid": appid }],
        "context": { "country_code": "US" },
        "data_request": { "include_assets": true },
    });
    // L'identifiant est dans la demande, pas dans l'adresse : un 404 dit
    // que l'API a bougé, pas que le jeu est inconnu.
    let Some(body) = get_text(
        client,
        &endpoints.steam_items,
        &[("input_json", &input.to_string())],
    )?
    else {
        return Err(Error::Status(404));
    };
    let items: SteamItems = serde_json::from_str(&body).map_err(Error::Body)?;
    // Un jeu inconnu revient avec `success` différent de 1 ; une liste
    // vide dit plutôt que la demande elle-même n'a pas été comprise : à
    // retenter, pas à classer pour de bon.
    let Some(item) = items.response.store_items.into_iter().next() else {
        return Err(Error::Empty);
    };
    if item.success != 1 {
        return Ok(Fetched::Unknown);
    }
    let cover_url = item.assets.and_then(|assets| {
        let format = assets.asset_url_format?;
        let file = assets.library_capsule?;
        format.contains("${FILENAME}").then(|| {
            format!(
                "{}{}",
                endpoints.steam_assets,
                format.replace("${FILENAME}", &file)
            )
        })
    });
    Ok(Fetched::Found(Metadata {
        official_name: item.name.filter(|name| !name.trim().is_empty()),
        cover: cover_url
            .map(|url| get_image_if(client, &url, online))
            .transpose()?
            .flatten(),
    }))
}

#[derive(Deserialize)]
struct GogGame {
    #[serde(rename = "_links")]
    links: Option<GogLinks>,
    #[serde(rename = "_embedded")]
    embedded: Option<GogEmbedded>,
}

#[derive(Deserialize)]
struct GogLinks {
    #[serde(rename = "boxArtImage")]
    box_art: Option<GogLink>,
}

#[derive(Deserialize)]
struct GogLink {
    href: String,
}

#[derive(Deserialize)]
struct GogEmbedded {
    product: Option<GogProduct>,
}

#[derive(Deserialize)]
struct GogProduct {
    title: Option<String>,
}

/// Le jeu GOG `id`, sa jaquette verticale (celle de GOG Galaxy). `online`
/// comme pour [`steam`].
pub fn gog(
    client: &Client,
    endpoints: &Endpoints,
    id: &str,
    online: &dyn Fn() -> bool,
) -> Result<Fetched, Error> {
    let Some(id) = numeric(id) else {
        return Ok(Fetched::Unknown);
    };
    if !online() {
        return Err(Error::Cut);
    }
    let url = format!("{}{id}", endpoints.gog_games);
    let Some(body) = get_text(client, &url, &[])? else {
        return Ok(Fetched::Unknown);
    };
    let game: GogGame = serde_json::from_str(&body).map_err(Error::Body)?;
    // L'adresse de l'image vient de la réponse : en HTTPS seulement, comme
    // l'API elle-même (un serveur de test local reste en HTTP).
    let secure = endpoints.gog_games.starts_with("https://");
    let cover = match game.links.and_then(|links| links.box_art) {
        Some(link) if !secure || link.href.starts_with("https://") => {
            get_image_if(client, &link.href, online)?
        }
        _ => None,
    };
    Ok(Fetched::Found(Metadata {
        official_name: game
            .embedded
            .and_then(|embedded| embedded.product)
            .and_then(|product| product.title)
            .filter(|title| !title.trim().is_empty()),
        cover,
    }))
}

/// L'image, si l'accès à Internet est toujours ouvert.
fn get_image_if(
    client: &Client,
    url: &str,
    online: &dyn Fn() -> bool,
) -> Result<Option<Cover>, Error> {
    if !online() {
        return Err(Error::Cut);
    }
    get_image(client, url)
}

/// Le corps d'une réponse 200, `None` sur 404.
fn get_text(client: &Client, url: &str, query: &[(&str, &str)]) -> Result<Option<String>, Error> {
    let mut request = client.agent.get(url).header("Accept", "application/json");
    for (key, value) in query {
        request = request.query(*key, *value);
    }
    let mut response = request.call()?;
    match response.status().as_u16() {
        200 => Ok(Some(
            response
                .body_mut()
                .with_config()
                .limit(JSON_LIMIT)
                .read_to_string()?,
        )),
        404 => Ok(None),
        status => Err(Error::Status(status)),
    }
}

/// L'image de `url` ; `None` si elle n'existe pas ou n'est pas une image.
fn get_image(client: &Client, url: &str) -> Result<Option<Cover>, Error> {
    let mut response = client.agent.get(url).call()?;
    match response.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        status => return Err(Error::Status(status)),
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(IMAGE_LIMIT)
        .read_to_vec()?;
    Ok(ImageFormat::sniff(&bytes).map(|format| Cover { bytes, format }))
}

#[cfg(test)]
mod tests;
