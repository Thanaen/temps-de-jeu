//! Lecture des fichiers texte VDF de Valve (KeyValues), clés comparées sans
//! casse : Steam écrit `libraryfolders` ou `LibraryFolders` selon l'âge du
//! fichier.

use std::path::Path;

use keyvalues_parser::{Obj, Value};

use crate::CatalogError;

/// Lit un fichier VDF et rend son objet racine.
pub(crate) fn read(path: &Path) -> Result<Obj<'static>, CatalogError> {
    let text = std::fs::read_to_string(path).map_err(|source| CatalogError::Io {
        path: path.to_owned(),
        source,
    })?;
    parse(&text).map_err(|message| CatalogError::Format {
        path: path.to_owned(),
        message,
    })
}

pub(crate) fn parse(text: &str) -> Result<Obj<'static>, String> {
    let vdf = keyvalues_parser::parse(text).map_err(|e| e.to_string())?;
    match vdf.value {
        Value::Obj(obj) => Ok(obj.into_owned()),
        Value::Str(_) => Err("la racine n'est pas un objet".into()),
    }
}

/// Première valeur de `key`, sans tenir compte de la casse.
pub(crate) fn get<'o>(obj: &'o Obj<'_>, key: &str) -> Option<&'o Value<'o>> {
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
