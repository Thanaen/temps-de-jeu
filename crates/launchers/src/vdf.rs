//! Lecture des fichiers texte VDF de Valve (KeyValues), clés comparées sans
//! casse : Steam écrit `libraryfolders` ou `LibraryFolders` selon l'âge du
//! fichier.

use std::path::Path;

use keyvalues_parser::{Obj, Parser, Value};

use crate::CatalogError;

/// Lit un fichier VDF et rend son objet racine. Un octet qui n'est pas de
/// l'UTF-8 (nom d'ami dans `localconfig.vdf`) ne fait pas perdre le fichier.
pub(crate) fn read(path: &Path) -> Result<Obj<'static>, CatalogError> {
    let bytes = std::fs::read(path).map_err(|source| CatalogError::Io {
        path: path.to_owned(),
        source,
    })?;
    parse(&String::from_utf8_lossy(&bytes)).map_err(|message| CatalogError::Format {
        path: path.to_owned(),
        message,
    })
}

/// Steam échappe les `\` qu'il écrit ; un fichier retouché à la main peut
/// contenir `"D:\SteamLibrary"`. Il est alors relu en prenant `\` tel quel.
pub(crate) fn parse(text: &str) -> Result<Obj<'static>, String> {
    let vdf = match keyvalues_parser::parse(text) {
        Ok(vdf) => vdf,
        Err(error) => Parser::new()
            .literal_special_chars(true)
            .parse(text)
            .map_err(|_| error.to_string())?,
    };
    match vdf.value {
        Value::Obj(obj) => Ok(obj.into_owned()),
        Value::Str(_) => Err("la racine n'est pas un objet".into()),
    }
}

/// Première valeur de `key`, sans tenir compte de la casse.
fn get<'o>(obj: &'o Obj<'_>, key: &str) -> Option<&'o Value<'o>> {
    obj.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, values)| values.first())
}

pub(crate) fn get_str<'o>(obj: &'o Obj<'_>, key: &str) -> Option<&'o str> {
    get(obj, key).and_then(Value::get_str)
}

pub(crate) fn get_obj<'o>(obj: &'o Obj<'_>, key: &str) -> Option<&'o Obj<'o>> {
    get(obj, key).and_then(Value::get_obj)
}
