//! Jaquette et nom officiel d'un jeu (FR-034, research.md R11), demandés au
//! relais du projet (contracts/proxy.md), qui interroge Steam ou GOG à sa
//! place. Chaque requête ne porte que la boutique et l'identifiant du jeu.

use serde::Deserialize;

use crate::{Client, Error};

/// Une boutique que le relais sait interroger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shop {
    Steam,
    Gog,
}

impl Shop {
    fn as_str(self) -> &'static str {
        match self {
            Shop::Steam => "steam",
            Shop::Gog => "gog",
        }
    }
}

/// Une réponse plus longue que ça n'est pas une fiche de jeu.
const JSON_LIMIT: u64 = 64 * 1024;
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
/// comme pour GOG, réécrit sans zéro en tête comme le relais l'attend ; tout
/// autre texte n'entre pas dans une adresse.
fn numeric(id: &str) -> Option<u64> {
    id.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| id.parse().ok())
        .flatten()
        .filter(|&id| id > 0)
}

/// La fiche que rend le relais.
#[derive(Deserialize)]
struct GameJson {
    known: bool,
    name: Option<String>,
    #[serde(default)]
    cover: bool,
}

/// Le jeu `id` de `shop`, demandé au relais `relay` (qui finit par `/`) :
/// sa fiche, puis sa jaquette s'il en a une. `online` est relu avant chaque
/// requête : l'accès coupé entre-temps, rien ne part (FR-036).
pub fn fetch(
    client: &Client,
    relay: &str,
    shop: Shop,
    id: &str,
    online: &dyn Fn() -> bool,
) -> Result<Fetched, Error> {
    let Some(id) = numeric(id) else {
        return Ok(Fetched::Unknown);
    };
    if !online() {
        return Err(Error::Cut);
    }
    let game_url = format!("{relay}v1/{}/{id}", shop.as_str());
    let mut response = client
        .agent
        .get(&game_url)
        .header("Accept", "application/json")
        .call()?;
    // Seul un 200 parle du jeu : un 404 dirait que le relais a bougé, et le
    // jeu est retenté plus tard.
    let status = response.status().as_u16();
    if status != 200 {
        return Err(Error::Status(status));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(JSON_LIMIT)
        .read_to_string()?;
    let game: GameJson = serde_json::from_str(&body).map_err(Error::Body)?;
    if !game.known {
        return Ok(Fetched::Unknown);
    }
    let cover = if game.cover {
        if !online() {
            return Err(Error::Cut);
        }
        get_cover(client, &format!("{game_url}/cover"))?
    } else {
        None
    };
    Ok(Fetched::Found(Metadata {
        official_name: game.name.filter(|name| !name.trim().is_empty()),
        cover,
    }))
}

/// La jaquette ; `None` sur 404 (le relais n'en a pas) ou si ce n'est pas
/// une image.
fn get_cover(client: &Client, url: &str) -> Result<Option<Cover>, Error> {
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
