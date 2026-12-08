//! Durées et nombres écrits selon `DESIGN.md` (T040).
//!
//! Le cœur ne connaît que deux langues, celles de l'app (FR-015). Il écrit
//! ce qui dépend d'un nombre : une durée, un nombre à milliers, un accord.
//! Les phrases, elles, vivent dans les catalogues de textes de l'interface.
//! Les espaces insécables sont écrites ici pour les durées et les milliers,
//! parce que ce sont des données et non des phrases.

use std::time::Duration;

/// Espace insécable : entre un nombre et son unité, et entre les groupes de
/// milliers en français (aucune des deux fontes n'a l'espace fine U+202F).
pub const NBSP: char = '\u{00A0}';

/// Langue de l'app (FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    Fr,
    #[default]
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

    /// Code de la langue, tel que les catalogues de textes le nomment.
    pub fn tag(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
        }
    }

    /// Accord : 0 et 1 sont au singulier en français, seul 1 l'est en
    /// anglais.
    pub fn is_singular(self, count: u64) -> bool {
        match self {
            Lang::Fr => count < 2,
            Lang::En => count == 1,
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

/// Durée affichée : « 2 h 05 », « 41 min », « moins de 1 min », « 0 min ».
pub fn duration(duration: Duration, lang: Lang) -> String {
    match DurationParts::of(duration) {
        DurationParts::Zero => format!("0{NBSP}min"),
        DurationParts::UnderMinute => match lang {
            Lang::Fr => format!("moins de 1{NBSP}min"),
            Lang::En => format!("less than 1{NBSP}min"),
        },
        DurationParts::Minutes(minutes) => format!("{minutes}{NBSP}min"),
        DurationParts::HoursMinutes { hours, minutes } => {
            format!("{}{NBSP}h{NBSP}{minutes:02}", number(hours, lang))
        }
    }
}

/// Durée lue par un lecteur d'écran : « 1 heure 24 minutes », « moins d’une
/// minute ». Les heures et les minutes sont toujours dites en toutes
/// lettres, avec l'accord de la langue.
pub fn duration_spoken(duration: Duration, lang: Lang) -> String {
    let unit = |count: u64, fr: (&str, &str), en: (&str, &str)| {
        let (one, many) = match lang {
            Lang::Fr => fr,
            Lang::En => en,
        };
        let word = if lang.is_singular(count) { one } else { many };
        format!("{}{NBSP}{word}", number(count, lang))
    };
    let hours = |n| unit(n, ("heure", "heures"), ("hour", "hours"));
    let minutes = |n| unit(n, ("minute", "minutes"), ("minute", "minutes"));
    match DurationParts::of(duration) {
        DurationParts::Zero => minutes(0),
        DurationParts::UnderMinute => match lang {
            Lang::Fr => "moins d’une minute".to_owned(),
            Lang::En => "less than a minute".to_owned(),
        },
        DurationParts::Minutes(m) => minutes(m),
        DurationParts::HoursMinutes {
            hours: h,
            minutes: 0,
        } => hours(h),
        DurationParts::HoursMinutes {
            hours: h,
            minutes: m,
        } => {
            format!("{} {}", hours(h), minutes(m))
        }
    }
}
