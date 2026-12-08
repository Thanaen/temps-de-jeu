//! Textes de l'interface (FR-015, research.md R13).
//!
//! Un catalogue Fluent par langue, embarqué dans l'exécutable. Les phrases,
//! les mots et leurs accords vivent dans les catalogues ; les durées et les
//! nombres écrits viennent de `tdj_core::format`. [`I18n`] est un global
//! GPUI : changer de langue, c'est `set_global` puis rafraîchir les fenêtres.

use std::time::Duration;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use gpui::Global;
use tdj_core::format::{DurationParts, Lang, number};
use unic_langid::LanguageIdentifier;

const FR: &str = include_str!("../locales/fr/main.ftl");
const EN: &str = include_str!("../locales/en/main.ftl");

/// Déclare l'énumération des identifiants d'un genre de message, avec leur
/// liste complète : un message ajouté ici est testé dans les deux catalogues,
/// et un message du catalogue qu'aucune énumération ne déclare fait échouer
/// le même test.
macro_rules! message_ids {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $id:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($variant,)+
        }

        impl $name {
            #[cfg(test)]
            const ALL: &[$name] = &[$($name::$variant,)+];

            const fn id(self) -> &'static str {
                match self {
                    $($name::$variant => $id,)+
                }
            }
        }
    };
}

message_ids! {
    /// Un texte sans paramètre.
    Text {
        AppName => "app-name",
        NavLabel => "nav-label",
        TabHome => "tab-home",
        TabHistory => "tab-history",
        TabGames => "tab-games",
        TabSettings => "tab-settings",
        UnrecognizedTitle => "unrecognized-title",
        DurationUnderMinute => "duration-spoken-under-minute",
        HomeToday => "home-today",
        HomeWeek => "home-week",
        HomeTop => "home-top",
        HomeChart => "home-chart",
        HomeNoGames => "home-no-games",
        HomeCollapse => "home-collapse",
        CompareSame => "compare-same",
        ReadyTitle => "ready-title",
        ReadyNoSetup => "ready-no-setup",
        ReadyPlay => "ready-play",
        ReadyClock => "ready-clock",
        ReadyPrivacy => "ready-privacy",
        ReadyAria => "ready-aria",
        LiveNow => "live-now",
        LiveIdleTitle => "live-idle-title",
        LiveIdleDetail => "live-idle-detail",
        LiveIdleAria => "live-idle-aria",
        LiveLost => "live-lost",
        DurationLessThan => "duration-less-than",
        SignalDegraded => "signal-degraded",
        SignalDegradedTip => "signal-degraded-tip",
        SignalAutostart => "signal-autostart",
        ChartUnderMinute => "chart-under-minute",
    }
}

message_ids! {
    /// Un texte à paramètres nommés, que l'appelant fournit déjà écrits
    /// (durée, heure, nom) : voir [`I18n::template`].
    Template {
        LiveSince => "live-since",
        LiveAria => "live-aria",
        CompareMore => "compare-more",
        CompareLess => "compare-less",
        UpdateAvailable => "signal-update",
        DateLong => "date-long",
        WeekdayShort => "weekday-short",
        ChartDay => "chart-day",
        ChartDayToday => "chart-day-today",
        NamedDuration => "named-duration",
    }
}

message_ids! {
    /// Un texte accordé avec un nombre : le catalogue choisit la forme selon
    /// la variable de [`Counted::variable`] et écrit `$number`.
    Counted {
        GamesCount => "games-count",
        OthersToday => "others-today",
        OthersWeek => "others-week",
        UnrecognizedPrograms => "unrecognized-programs",
        UnrecognizedWaiting => "unrecognized-waiting",
        SpokenHours => "duration-spoken-hours",
        SpokenMinutes => "duration-spoken-minutes",
    }
}

impl Counted {
    /// Nom de la variable que le sélecteur du message lit.
    const fn variable(self) -> &'static str {
        match self {
            Counted::GamesCount
            | Counted::OthersToday
            | Counted::OthersWeek
            | Counted::UnrecognizedPrograms
            | Counted::UnrecognizedWaiting => "count",
            Counted::SpokenHours => "hours",
            Counted::SpokenMinutes => "minutes",
        }
    }
}

pub struct I18n {
    lang: Lang,
    bundle: FluentBundle<FluentResource>,
}

impl Global for I18n {}

impl I18n {
    pub fn new(lang: Lang) -> I18n {
        let (tag, source) = match lang {
            Lang::Fr => ("fr", FR),
            Lang::En => ("en", EN),
        };
        let id: LanguageIdentifier = tag.parse().expect("code de langue valide");
        let mut bundle = FluentBundle::new(vec![id]);
        // Sans les marques d'isolation bidirectionnelle : elles s'afficheraient
        // comme des carrés dans une fonte qui ne les connaît pas.
        bundle.set_use_isolating(false);
        bundle
            .add_resource(parse(tag, source))
            .expect("identifiants de textes uniques");
        I18n { lang, bundle }
    }

    pub fn text(&self, message: Text) -> String {
        self.format(message.id(), None)
    }

    /// Un texte à paramètres nommés. Les valeurs arrivent déjà écrites : les
    /// durées par [`tdj_core::format`], les noms tels que la base les donne.
    pub fn template(&self, message: Template, args: &[(&'static str, &str)]) -> String {
        let mut fluent = FluentArgs::new();
        for (name, value) in args {
            fluent.set(*name, value.to_string());
        }
        self.format(message.id(), Some(&fluent))
    }

    /// Un nombre de la langue de l'app (« 1 240 », « 1,240 »).
    pub fn number(&self, value: u64) -> String {
        number(value, self.lang)
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Un jour du calendrier, en toutes lettres : « vendredi 4 décembre ».
    pub fn date_long(&self, day: jiff::civil::Date) -> String {
        let weekday = i64::from(day.weekday().to_monday_one_offset());
        let (number, month) = (i64::from(day.day()), i64::from(day.month()));
        let mut args = FluentArgs::new();
        args.set("weekday", weekday);
        args.set("day", number);
        args.set("month", month);
        self.format(Template::DateLong.id(), Some(&args))
    }

    /// Le jour de la semaine, abrégé : « lun. », « Mon ».
    pub fn weekday_short(&self, day: jiff::civil::Date) -> String {
        let mut args = FluentArgs::new();
        args.set("weekday", i64::from(day.weekday().to_monday_one_offset()));
        self.format(Template::WeekdayShort.id(), Some(&args))
    }

    /// Un texte accordé : « 0 jeu », « 1 jeu », « 2 jeux ».
    pub fn count(&self, message: Counted, n: u64) -> String {
        let mut args = FluentArgs::new();
        args.set(message.variable(), n);
        args.set("number", number(n, self.lang));
        self.format(message.id(), Some(&args))
    }

    /// Durée lue par un lecteur d'écran : « 1 heure 24 minutes », « moins
    /// d'une minute ». Le choix du message suit la durée, les mots et les
    /// accords viennent du catalogue.
    pub fn duration_spoken(&self, duration: Duration) -> String {
        match DurationParts::of(duration) {
            DurationParts::Zero => self.count(Counted::SpokenMinutes, 0),
            DurationParts::UnderMinute => self.text(Text::DurationUnderMinute),
            DurationParts::Minutes(minutes) => self.count(Counted::SpokenMinutes, minutes),
            DurationParts::HoursMinutes { hours, minutes: 0 } => {
                self.count(Counted::SpokenHours, hours)
            }
            DurationParts::HoursMinutes { hours, minutes } => format!(
                "{} {}",
                self.count(Counted::SpokenHours, hours),
                self.count(Counted::SpokenMinutes, minutes)
            ),
        }
    }

    fn format(&self, id: &str, args: Option<&FluentArgs>) -> String {
        let pattern = self
            .bundle
            .get_message(id)
            .and_then(|message| message.value());
        let Some(pattern) = pattern else {
            debug_assert!(false, "message {id} absent du catalogue");
            return id.to_owned();
        };
        let mut errors = Vec::new();
        let text = self.bundle.format_pattern(pattern, args, &mut errors);
        debug_assert!(errors.is_empty(), "{id} : {errors:?}");
        text.into_owned()
    }
}

fn parse(tag: &str, source: &str) -> FluentResource {
    FluentResource::try_new(source.to_owned())
        .unwrap_or_else(|(_, errors)| panic!("catalogue {tag} invalide : {errors:?}"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_bundle::FluentResource;
    use fluent_syntax::ast::Entry;

    use super::*;

    /// Identifiants des messages d'un catalogue, lus dans son arbre syntaxique.
    fn catalog_ids(source: &str) -> BTreeSet<String> {
        let resource: FluentResource = parse("test", source);
        resource
            .entries()
            .filter_map(|entry| match entry {
                Entry::Message(message) => Some(message.id.name.to_owned()),
                _ => None,
            })
            .collect()
    }

    fn declared_ids() -> BTreeSet<String> {
        let texts = Text::ALL.iter().map(|m| m.id());
        let counted = Counted::ALL.iter().map(|m| m.id());
        let templates = Template::ALL.iter().map(|m| m.id());
        texts
            .chain(counted)
            .chain(templates)
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn both_catalogs_hold_exactly_the_declared_messages() {
        assert_eq!(catalog_ids(FR), declared_ids());
        assert_eq!(catalog_ids(EN), declared_ids());
    }

    #[test]
    fn every_message_formats_without_error_in_both_languages() {
        for lang in [Lang::Fr, Lang::En] {
            let i18n = I18n::new(lang);
            for message in Text::ALL {
                let pattern = i18n.bundle.get_message(message.id()).unwrap();
                let mut errors = Vec::new();
                i18n.bundle
                    .format_pattern(pattern.value().unwrap(), None, &mut errors);
                assert!(errors.is_empty(), "{message:?} en {lang:?} : {errors:?}");
            }
            let day = jiff::civil::date(2026, 12, 1);
            assert!(!i18n.date_long(day).is_empty());
            assert!(!i18n.weekday_short(day).is_empty());
            for message in Template::ALL {
                // Tous les paramètres que les messages connaissent ; `format`
                // vérifie qu'aucun ne manque (`debug_assert!`).
                let args = [
                    "game", "duration", "time", "date", "version", "name", "weekday", "day",
                    "month",
                ];
                let args: Vec<_> = args.iter().map(|name| (*name, "1")).collect();
                assert!(
                    !i18n.template(*message, &args).is_empty(),
                    "{message:?} en {lang:?}"
                );
            }
            for message in Counted::ALL {
                // `format` vérifie l'absence d'erreur (`debug_assert!`).
                let text = i18n.count(*message, 2);
                assert!(!text.is_empty(), "{message:?} en {lang:?}");
            }
        }
    }

    #[test]
    fn french_counts_zero_and_one_as_singular() {
        let fr = I18n::new(Lang::Fr);
        assert_eq!(fr.count(Counted::GamesCount, 0), "0\u{a0}jeu");
        assert_eq!(fr.count(Counted::GamesCount, 1), "1\u{a0}jeu");
        assert_eq!(fr.count(Counted::GamesCount, 2), "2\u{a0}jeux");
        assert_eq!(fr.count(Counted::GamesCount, 1_240), "1\u{a0}240\u{a0}jeux");
    }

    #[test]
    fn english_counts_only_one_as_singular() {
        let en = I18n::new(Lang::En);
        assert_eq!(en.count(Counted::GamesCount, 0), "0\u{a0}games");
        assert_eq!(en.count(Counted::GamesCount, 1), "1\u{a0}game");
        assert_eq!(en.count(Counted::GamesCount, 1_240), "1,240\u{a0}games");
    }

    fn minutes(n: u64) -> Duration {
        Duration::from_secs(n * 60)
    }

    #[test]
    fn spoken_durations_agree_in_number_in_french() {
        let fr = I18n::new(Lang::Fr);
        let said = |n| fr.duration_spoken(minutes(n)).replace('\u{a0}', "~");
        assert_eq!(said(84), "1~heure 24~minutes");
        assert_eq!(said(120), "2~heures");
        assert_eq!(said(121), "2~heures 1~minute");
        assert_eq!(said(1), "1~minute");
        assert_eq!(said(0), "0~minute");
        assert_eq!(
            fr.duration_spoken(Duration::from_secs(20)),
            "moins d’une minute"
        );
    }

    #[test]
    fn spoken_durations_agree_in_number_in_english() {
        let en = I18n::new(Lang::En);
        let said = |n| en.duration_spoken(minutes(n)).replace('\u{a0}', "~");
        assert_eq!(said(84), "1~hour 24~minutes");
        assert_eq!(said(0), "0~minutes");
        assert_eq!(said(1), "1~minute");
        assert_eq!(said(60 * 1_234), "1,234~hours");
        assert_eq!(
            en.duration_spoken(Duration::from_secs(20)),
            "less than a minute"
        );
    }

    #[test]
    fn tabs_are_named_in_the_language_of_the_app() {
        assert_eq!(I18n::new(Lang::Fr).text(Text::TabHistory), "Historique");
        assert_eq!(I18n::new(Lang::En).text(Text::TabHistory), "History");
    }
}
