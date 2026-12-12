//! Jaquette et nom officiel d'un jeu (FR-034, research.md R11), demandés au
//! relais du projet (contracts/proxy.md), qui interroge Steam ou GOG à sa
//! place. Chaque requête ne porte que la boutique et l'identifiant du jeu.

use serde::Deserialize;

use crate::{Error, Relay, read_json};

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

/// Une jaquette de 300 × 450 pèse quelques dizaines de Kio.
const IMAGE_LIMIT: u64 = 8 * 1024 * 1024;

/// Ce que le relais dit du jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// Le jeu est connu ; il peut n'avoir ni nom ni jaquette.
    Found(Metadata),
    /// La boutique ne connaît pas cet identifiant (ou le relais ne
    /// l'accepte pas) : inutile de redemander.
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

impl Cover {
    /// `None` si ce n'est ni du JPEG, ni du PNG, ni du WebP.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Cover> {
        ImageFormat::sniff(&bytes).map(|format| Cover { bytes, format })
    }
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

/// Le plus grand identifiant que le relais accepte (contracts/proxy.md).
const MAX_ID: u64 = (1 << 40) - 1;

/// Un identifiant de boutique, qui n'est qu'une suite de chiffres pour Steam
/// comme pour GOG, réécrit sans zéro en tête comme le relais l'attend ; tout
/// autre texte, et tout nombre que le relais refuse, n'entre pas dans une
/// adresse.
fn numeric(id: &str) -> Option<u64> {
    id.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| id.parse().ok())
        .flatten()
        .filter(|id| (1..=MAX_ID).contains(id))
}

/// La fiche que rend le relais.
#[derive(Deserialize)]
struct GameJson {
    known: bool,
    name: Option<String>,
    #[serde(default)]
    cover: bool,
}

/// Le jeu `id` de `shop`, demandé au relais : sa fiche, puis sa jaquette
/// s'il en a une. `online` est relu avant chaque requête : l'accès coupé
/// entre-temps, rien ne part (FR-036).
pub fn fetch(
    relay: &Relay,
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
    let game_path = format!("v1/{}/{id}", shop.as_str());
    let mut response = relay
        .get(&game_path)
        .header("Accept", "application/json")
        .call()?;
    // Seul un 200 parle du jeu : un 404 dirait que le relais a bougé, et le
    // jeu est retenté plus tard.
    let status = response.status().as_u16();
    if status != 200 {
        return Err(Error::Status(status));
    }
    let game: GameJson = read_json(&mut response)?;
    if !game.known {
        return Ok(Fetched::Unknown);
    }
    let cover = if game.cover {
        if !online() {
            return Err(Error::Cut);
        }
        get_cover(relay, &format!("{game_path}/cover"))?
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
fn get_cover(relay: &Relay, path: &str) -> Result<Option<Cover>, Error> {
    let mut response = relay.get(path).call()?;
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
    Ok(Cover::from_bytes(bytes))
}

#[cfg(test)]
mod tests;
