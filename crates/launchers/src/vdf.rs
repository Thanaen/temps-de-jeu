//! Lecture des fichiers texte VDF de Valve (KeyValues), clés comparées sans
//! casse : Steam écrit `libraryfolders` ou `LibraryFolders` selon l'âge du
//! fichier.

use std::ops::Range;
use std::path::Path;

use keyvalues_parser::{Obj, Parser, Value};

use crate::CatalogError;

/// Lit un fichier VDF et rend son objet racine. Un octet qui n'est pas de
/// l'UTF-8 (nom d'ami dans `localconfig.vdf`) ne fait pas perdre le fichier.
pub(crate) fn read(path: &Path) -> Result<Obj<'static>, CatalogError> {
    let text = read_text(path)?;
    parse(&text).map_err(|message| format_error(path, message))
}

/// L'objet atteint par `keys` depuis la racine d'un fichier VDF (voir
/// [`at`]), ou `None` s'il n'y est pas.
pub(crate) fn read_at(path: &Path, keys: &[&str]) -> Result<Option<Obj<'static>>, CatalogError> {
    let text = read_text(path)?;
    at(&text, keys).map_err(|message| format_error(path, message))
}

/// L'objet atteint par `keys` depuis la racine du texte. Seul cet objet est
/// lu en arbre quand un survol du texte le trouve : `localconfig.vdf` pèse
/// plusieurs mégaoctets, amis et discussions compris, pour quelques
/// centaines de kilooctets d'applis (docs/perf/import-temps.md). Le reste du
/// texte n'est alors pas vérifié : abîmé hors de cet objet, il le rend quand
/// même. Sinon, tout le texte est lu comme par [`read`].
fn at(text: &str, keys: &[&str]) -> Result<Option<Obj<'static>>, String> {
    if let Some(found) = span_at(text, keys).and_then(|span| parse(&text[span]).ok()) {
        return Ok(Some(found));
    }
    Ok(obj_at(&parse(text)?, keys).map(|obj| obj.clone().into_owned()))
}

/// L'objet atteint depuis `root` par la première valeur de chaque clé de
/// `keys`, comme [`get_obj`].
fn obj_at<'o>(root: &'o Obj<'o>, keys: &[&str]) -> Option<&'o Obj<'o>> {
    keys.iter().try_fold(root, |obj, key| get_obj(obj, key))
}

fn read_text(path: &Path) -> Result<String, CatalogError> {
    let bytes = std::fs::read(path).map_err(|source| CatalogError::Io {
        path: path.to_owned(),
        source,
    })?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|invalid| String::from_utf8_lossy(invalid.as_bytes()).into_owned()))
}

fn format_error(path: &Path, message: String) -> CatalogError {
    CatalogError::Format {
        path: path.to_owned(),
        message,
    }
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

/// Un élément du texte : une chaîne (entre guillemets ou non), avec la
/// position de son premier octet, ou une accolade.
enum Token<'t> {
    Str { text: &'t str, start: usize },
    Open,
    Close,
}

/// Survol du texte, sans arbre. S'arrête à la fin du texte, et aussi devant
/// ce qu'il ne suit pas : `#include`, condition `[$WIN32]`. Il lit `\` comme
/// un échappement, ce que fait Steam : un fichier retouché à la main avec
/// des `\` seuls (`"D:\Jeux"`) peut y être découpé autrement que par
/// [`parse`].
struct Tokens<'t> {
    text: &'t str,
    pos: usize,
}

impl<'t> Iterator for Tokens<'t> {
    type Item = Token<'t>;

    fn next(&mut self) -> Option<Token<'t>> {
        let bytes = self.text.as_bytes();
        loop {
            while bytes.get(self.pos).is_some_and(u8::is_ascii_whitespace) {
                self.pos += 1;
            }
            if !bytes[self.pos..].starts_with(b"//") {
                break;
            }
            self.pos += bytes[self.pos..]
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(bytes.len() - self.pos);
        }
        let start = self.pos;
        match *bytes.get(start)? {
            b'{' => {
                self.pos += 1;
                Some(Token::Open)
            }
            b'}' => {
                self.pos += 1;
                Some(Token::Close)
            }
            b'"' => {
                let mut end = start + 1;
                loop {
                    match *bytes.get(end)? {
                        b'"' => break,
                        b'\\' => end += 2,
                        _ => end += 1,
                    }
                }
                self.pos = end + 1;
                Some(Token::Str {
                    text: &self.text[start + 1..end],
                    start,
                })
            }
            b'#' | b'[' => None,
            _ => {
                let len = bytes[start..]
                    .iter()
                    .position(|&b| b.is_ascii_whitespace() || matches!(b, b'{' | b'}' | b'"'))
                    .unwrap_or(bytes.len() - start);
                self.pos += len;
                Some(Token::Str {
                    text: &self.text[start..self.pos],
                    start,
                })
            }
        }
    }
}

impl Tokens<'_> {
    /// Passe l'objet dont l'accolade ouvrante vient d'être lue.
    fn skip_object(&mut self) -> Option<()> {
        let mut depth = 1;
        while depth > 0 {
            match self.next()? {
                Token::Open => depth += 1,
                Token::Close => depth -= 1,
                Token::Str { .. } => {}
            }
        }
        Some(())
    }
}

/// Le texte qui va de la dernière clé de `keys` à l'accolade fermant son
/// objet, atteint depuis l'objet racine par la première occurrence, dans le
/// texte, de chaque clé (sans casse). C'est la valeur que rend [`get_obj`]
/// tant que chaque clé n'y est écrite que d'une casse, comme le fait Steam :
/// sinon, [`get_obj`] prend la casse qui vient d'abord dans l'ordre des
/// octets (`Apps` avant `apps`). `None` si le chemin manque ou que le texte
/// sort de ce que suit [`Tokens`] : l'appelant lit tout.
fn span_at(text: &str, keys: &[&str]) -> Option<Range<usize>> {
    let (&first, _) = keys.split_first()?;
    let mut tokens = Tokens { text, pos: 0 };
    let (Token::Str { .. }, Token::Open) = (tokens.next()?, tokens.next()?) else {
        return None;
    };
    let mut wanted_key = first;
    let mut level = 0;
    loop {
        let Token::Str { text: key, start } = tokens.next()? else {
            return None;
        };
        let wanted = key.eq_ignore_ascii_case(wanted_key);
        match tokens.next()? {
            Token::Open if wanted => {
                level += 1;
                let Some(&next) = keys.get(level) else {
                    tokens.skip_object()?;
                    return Some(start..tokens.pos);
                };
                wanted_key = next;
            }
            Token::Open => tokens.skip_object()?,
            Token::Str { .. } if !wanted => {}
            Token::Str { .. } | Token::Close => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [&str; 4] = ["Software", "Valve", "Steam", "apps"];

    /// Ce que donne la lecture de tout le texte.
    fn full(text: &str) -> Result<Option<Obj<'static>>, String> {
        Ok(obj_at(&parse(text)?, &APPS).map(|obj| obj.clone().into_owned()))
    }

    #[test]
    fn reading_the_apps_gives_what_the_full_read_gives() {
        let fixture = include_str!("../../../tests/fixtures/steam/localconfig.vdf");
        for text in [
            fixture,
            // Autour du chemin : objets voisins, commentaires, chaînes non
            // citées, accolades et guillemets échappés dans les chaînes.
            "// en-tête\n\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n\t\t\"1\"\t\"a { b \\\" } c\"\n\t\t\"n\" { \"x\" \"}\" }\n\t}\n\tsoftware\n\t{\n\t\tValve { Steam { \"Apps\" { \"10\" { \"Playtime\" \"3\" } } } }\n\t}\n}\n",
            // Pas de chemin, ou un chemin qui mène à une chaîne.
            "\"UserLocalConfigStore\"\n{\n}\n",
            "\"Root\" { \"Software\" \"x\" }",
            // Une même clé écrite deux fois : la première compte.
            "\"Root\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"1\" { \"Playtime\" \"1\" } } \"apps\" { \"2\" { \"Playtime\" \"2\" } } } } } }",
            // Fin abrupte, dans l'objet cherché comme avant lui.
            "\"Root\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"10\" {",
            "\"Root\" { \"friends\" { \"a\" \"b",
            "\"Root\" { \"a\" \"b\\",
            // Condition et inclusion.
            "\"Root\" { \"a\" \"b\" [$WIN32] \"Software\" { } }",
            "#include \"autre.vdf\"\n\"Root\" { }",
        ] {
            assert_eq!(at(text, &APPS), full(text), "{text}");
        }
        // Le fichier de test de Steam passe par le survol.
        assert!(span_at(fixture, &APPS).is_some());
    }

    #[test]
    fn a_text_broken_outside_the_apps_still_gives_them() {
        let apps = "\"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"10\" { \"Playtime\" \"3\" } } } } }";
        // Une clé sans valeur avant, puis après les applis.
        for text in [
            format!("\"Root\" {{ \"friends\" {{ \"a\" }} {apps} }}"),
            format!("\"Root\" {{ {apps} \"friends\" {{ \"a\" }} }}"),
        ] {
            assert!(parse(&text).is_err());
            let found = at(&text, &APPS).unwrap().unwrap();
            assert_eq!(
                found,
                parse("\"apps\" { \"10\" { \"Playtime\" \"3\" } }").unwrap()
            );
        }
    }

    /// Limite connue : deux casses d'une même clé. La lecture complète
    /// prend celle qui vient d'abord dans l'ordre des octets, le survol la
    /// première du texte. Steam n'écrit qu'une casse par fichier.
    #[test]
    fn two_casings_of_a_key_take_the_first_in_the_text() {
        let text = "\"Root\" { \"software\" { \"Valve\" { \"Steam\" { \"apps\" { \"1\" { } } } } } \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"2\" { } } } } } }";
        let first = at(text, &APPS).unwrap().unwrap();
        assert!(first.contains_key("1"));
        let sorted = full(text).unwrap().unwrap();
        assert!(sorted.contains_key("2"));
    }
}
