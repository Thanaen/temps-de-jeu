//! Durées découpées et nombres écrits selon `DESIGN.md` (T040).
//!
//! Le cœur ne connaît que deux langues, celles de l'app (FR-015). Il découpe
//! une durée comme elle s'affiche ([`DurationParts`]) et écrit les nombres à
//! milliers, dont les espaces insécables sont de la donnée. Les mots (« moins
//! de », « 1 heure », « 2 heures », 0 et 1 au singulier en français) et la
//! durée écrite vivent dans les catalogues de textes de l'interface, qui
//! s'appuient sur les règles de pluriel de Fluent : un mot n'a qu'une source.

use std::time::Duration;

/// Espace insécable : entre un nombre et son unité, et entre les groupes de
/// milliers en français (aucune des deux fontes n'a l'espace fine U+202F).
pub const NBSP: char = '\u{00A0}';

/// Langue de l'app (FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    /// Français si le code BCP 47 de l'OS commence par `fr` (`fr`, `fr-CA`,
    /// `fr_BE.UTF-8`), anglais pour tout le reste.
    pub fn from_tag(tag: &str) -> Lang {
        let primary = tag.split(['-', '_', '.']).next().unwrap_or("");
        if primary.eq_ignore_ascii_case("fr") {
            Lang::Fr
        } else {
            Lang::En
        }
    }
}

/// Une durée découpée comme elle s'affiche. Jamais de secondes : les minutes
/// sont tronquées, et une durée non nulle sous la minute reste distincte de
/// zéro (FR-006, « 0 min » veut dire zéro).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DurationParts {
    Zero,
    UnderMinute,
    Minutes(u64),
    HoursMinutes { hours: u64, minutes: u64 },
}

impl DurationParts {
    pub fn of(duration: Duration) -> DurationParts {
        let total = duration.as_secs() / 60;
        match (duration.is_zero(), total) {
            (true, _) => DurationParts::Zero,
            (false, 0) => DurationParts::UnderMinute,
            (false, 1..=59) => DurationParts::Minutes(total),
            (false, _) => DurationParts::HoursMinutes {
                hours: total / 60,
                minutes: total % 60,
            },
        }
    }

    /// Ce qu'il faut ajouter à `duration` pour qu'elle s'affiche autrement :
    /// la plus petite durée à zéro (« moins de 1 min » remplace « 0 min »),
    /// sinon le reste jusqu'à la minute suivante.
    pub fn until_change(duration: Duration) -> Duration {
        const MINUTE_NS: u128 = 60_000_000_000;
        if duration.is_zero() {
            return Duration::from_nanos(1);
        }
        let left = MINUTE_NS - duration.as_nanos() % MINUTE_NS;
        Duration::from_nanos(u64::try_from(left).unwrap_or(u64::MAX))
    }
}

/// Nombre entier avec ses séparateurs de milliers : « 12 345 » (espaces
/// insécables) en français, « 12,345 » en anglais.
pub fn number(value: u64, lang: Lang) -> String {
    let digits = value.to_string();
    let separator = match lang {
        Lang::Fr => NBSP,
        Lang::En => ',',
    };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// Durée écrite, comme l'écran l'affiche : « 2 h 05 », « 41 min », « moins
/// de 1 min », « 0 min ». `less_than` (« moins de ») est le seul mot : il vient
/// du catalogue de textes, et une durée n'a pas d'autre texte.
pub fn duration_text(duration: Duration, lang: Lang, less_than: &str) -> String {
    match DurationParts::of(duration) {
        DurationParts::Zero => format!("0{NBSP}min"),
        DurationParts::UnderMinute => format!("{less_than} 1{NBSP}min"),
        DurationParts::Minutes(minutes) => format!("{minutes}{NBSP}min"),
        DurationParts::HoursMinutes { hours, minutes } => {
            format!("{}{NBSP}h{NBSP}{minutes:02}", number(hours, lang))
        }
    }
}

/// Clé de comparaison d'un nom : en minuscules, sans accents latins, les
/// ligatures dépliées (« Œuvre » et « oeuvre » se valent). Elle range les jeux
/// à égalité dans un ordre que lit un humain, et servira à la recherche.
/// Les écritures non latines passent telles quelles, en minuscules.
pub fn search_key(name: &str) -> String {
    let mut key = String::with_capacity(name.len());
    for c in name.chars().flat_map(char::to_lowercase) {
        match fold(c) {
            Some(folded) => key.push_str(folded),
            None => key.push(c),
        }
    }
    key
}

/// Clé de tri d'un nom, pour une liste rangée par nom : [`search_key`], sans
/// majuscules, accents ni ligatures (« Écho.exe » avec les E), et ses
/// nombres dans l'ordre des nombres (« outil-9.exe » avant
/// « outil-10.exe »).
pub fn sort_key(name: &str) -> SortKey {
    let key = search_key(name);
    let mut pieces = Vec::new();
    let mut chars = key.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::from(c);
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                digits.push(d);
            }
            let digits = digits.trim_start_matches('0').to_owned();
            pieces.push(Piece::Number(digits.len(), digits));
        } else {
            pieces.push(Piece::Char(c));
        }
    }
    SortKey(pieces)
}

/// Ce que rend [`sort_key`] : se compare dans l'ordre d'une liste par nom.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SortKey(Vec<Piece>);

/// Un morceau de clé : un caractère, ou un nombre, rangé par sa longueur
/// puis ses chiffres, sans les zéros de tête. Un nombre se range où se
/// rangerait son premier chiffre.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Char(char),
    Number(usize, String),
}

impl Ord for Piece {
    fn cmp(&self, other: &Piece) -> std::cmp::Ordering {
        match (self, other) {
            (Piece::Char(a), Piece::Char(b)) => a.cmp(b),
            (Piece::Number(a, x), Piece::Number(b, y)) => (a, x).cmp(&(b, y)),
            (Piece::Char(a), Piece::Number(..)) => a.cmp(&'0'),
            (Piece::Number(..), Piece::Char(b)) => '0'.cmp(b),
        }
    }
}

impl PartialOrd for Piece {
    fn partial_cmp(&self, other: &Piece) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        'þ' => "th",
        'ð' => "d",
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' | 'ﬆ' => "st",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duration_shows_differently_exactly_after_until_change() {
        let ms = Duration::from_millis;
        for duration in [
            Duration::ZERO,
            ms(1),
            ms(59_999),
            ms(60_000),
            ms(61_500),
            ms(3_599_999),
            ms(3_600_000),
            ms(36_000_123),
        ] {
            let wait = DurationParts::until_change(duration);
            let shown = DurationParts::of(duration);
            assert_ne!(DurationParts::of(duration + wait), shown, "{duration:?}");
            let just_before = duration + wait - Duration::from_nanos(1);
            assert_eq!(DurationParts::of(just_before), shown, "{duration:?}");
        }
    }
}
