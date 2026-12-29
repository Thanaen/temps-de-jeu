//! Lecture des bibliothèques de Heroic, pour les noms des jeux GOG et les
//! jaquettes (`store_cache/*_library.json`, `sideload_apps/library.json`).
//! Elles gardent la page de boutique de chaque jeu possédé, installé ou
//! non : plusieurs Mio pour une grande bibliothèque, relus à chaque
//! relecture des catalogues. L'analyse ne garde donc que les champs voulus
//! de chaque jeu, sans construire le reste (docs/perf/catalogues.md).
//!
//! Une entrée qui n'est pas un objet est sautée sans cacher les autres ; un
//! champ voulu d'un autre type que texte se lit comme absent. Un fichier
//! abîmé ne rend aucun jeu, de même qu'une clé voulue en double dans une
//! entrée (ce que n'écrit pas `JSON.stringify`, dont Heroic se sert). Ce
//! qui est sauté n'est que survolé : un texte mal formé à l'intérieur (une
//! moitié d'emoji coupée, par exemple) ne cache plus la bibliothèque.

use std::fmt;
use std::path::Path;

use serde::Deserialize;
use serde::de::{
    self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor,
    value::MapAccessDeserializer,
};

/// Un jeu d'une bibliothèque, réduit aux champs lus ici.
#[derive(Deserialize)]
pub(super) struct Listed {
    #[serde(default, deserialize_with = "text")]
    pub app_name: Option<String>,
    #[serde(default, deserialize_with = "text")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "text")]
    pub art_square: Option<String>,
}

/// Les jeux de la liste `key` du fichier `path` ; aucun si le fichier
/// manque ou est abîmé.
pub(super) fn listed(path: &Path, key: &'static str) -> Vec<Listed> {
    // Lu d'un bloc : au fil d'un `io::Read`, l'analyse est cinq fois plus
    // lente, pour ne gagner que la taille du fichier.
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let mut json = serde_json::Deserializer::from_slice(&bytes);
    Library(key)
        .deserialize(&mut json)
        .and_then(|games| json.end().map(|()| games))
        .unwrap_or_default()
}

/// Le document entier : un objet dont seule la clé voulue compte.
struct Library(&'static str);

/// La liste des jeux : un tableau, ou un objet dont seules les valeurs
/// comptent.
struct Entries;

/// Un jeu de la liste, ou rien quand ce n'est pas un objet.
struct Entry(Option<Listed>);

impl<'de> DeserializeSeed<'de> for Library {
    type Value = Vec<Listed>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<Listed>, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Library {
    type Value = Vec<Listed>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("une bibliothèque de Heroic")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<Listed>, A::Error> {
        let mut games = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            if key == self.0 {
                games = map.next_value_seed(Entries)?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(games)
    }
}

impl<'de> DeserializeSeed<'de> for Entries {
    type Value = Vec<Listed>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<Listed>, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Entries {
    type Value = Vec<Listed>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("une liste de jeux")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Listed>, A::Error> {
        let mut games = Vec::new();
        while let Some(Entry(game)) = seq.next_element()? {
            games.extend(game);
        }
        Ok(games)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Vec<Listed>, A::Error> {
        let mut games = Vec::new();
        while let Some((IgnoredAny, Entry(game))) = map.next_entry()? {
            games.extend(game);
        }
        Ok(games)
    }
}

/// Ce qu'un champ et une entrée sautent l'un et l'autre : booléens,
/// nombres, `null` et tableaux, les types de valeur que rend `serde_json`
/// en dehors des textes et des objets. Chacun dit lui-même ce qu'il fait
/// d'un texte et d'un objet.
macro_rules! skip_others {
    ($value:expr) => {
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok($value)
        }
    };
}

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Entry, D::Error> {
        struct EntryVisitor;
        impl<'de> Visitor<'de> for EntryVisitor {
            type Value = Entry;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("un jeu")
            }

            skip_others!(Entry(None));

            fn visit_str<E: de::Error>(self, _: &str) -> Result<Entry, E> {
                Ok(Entry(None))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Entry, A::Error> {
                Listed::deserialize(MapAccessDeserializer::new(map)).map(|game| Entry(Some(game)))
            }
        }
        deserializer.deserialize_any(EntryVisitor)
    }
}

/// Un texte, ou rien quand la valeur est d'un autre type.
fn text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    struct TextVisitor;
    impl<'de> Visitor<'de> for TextVisitor {
        type Value = Option<String>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("un texte")
        }

        skip_others!(None);

        fn visit_str<E: de::Error>(self, text: &str) -> Result<Option<String>, E> {
            Ok(Some(text.to_owned()))
        }

        fn visit_string<E: de::Error>(self, text: String) -> Result<Option<String>, E> {
            Ok(Some(text))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Option<String>, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }
    deserializer.deserialize_any(TextVisitor)
}
