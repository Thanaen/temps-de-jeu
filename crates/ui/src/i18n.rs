//! Textes de l'interface (FR-015, research.md R13).
//!
//! Un catalogue Fluent par langue, embarqué dans l'exécutable. Les phrases
//! et leurs accords vivent dans les catalogues ; les durées et les nombres
//! viennent de `tdj_core::format`.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use tdj_core::format::Lang;
use unic_langid::LanguageIdentifier;

const FR: &str = include_str!("../locales/fr/main.ftl");
const EN: &str = include_str!("../locales/en/main.ftl");

/// Identifiants des textes. Un test vérifie que chacun existe dans les deux
/// catalogues.
pub mod msg {
    pub const APP_NAME: &str = "app-name";
    pub const NAV_LABEL: &str = "nav-label";
    pub const TAB_HOME: &str = "tab-home";
    pub const TAB_HISTORY: &str = "tab-history";
    pub const TAB_GAMES: &str = "tab-games";
    pub const TAB_SETTINGS: &str = "tab-settings";
    pub const GAMES_COUNT: &str = "games-count";

    #[cfg(test)]
    pub(super) const ALL: [&str; 7] = [
        APP_NAME,
        NAV_LABEL,
        TAB_HOME,
        TAB_HISTORY,
        TAB_GAMES,
        TAB_SETTINGS,
        GAMES_COUNT,
    ];
}

pub struct I18n {
    lang: Lang,
    bundle: FluentBundle<FluentResource>,
}

impl I18n {
    pub fn new(lang: Lang) -> I18n {
        let (tag, source) = match lang {
            Lang::Fr => ("fr", FR),
            Lang::En => ("en", EN),
        };
        let id: LanguageIdentifier = tag.parse().expect("code de langue valide");
        let resource = FluentResource::try_new(source.to_owned())
            .unwrap_or_else(|(_, errors)| panic!("catalogue {tag} invalide : {errors:?}"));
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        // Sans les marques d'isolation bidirectionnelle : elles s'afficheraient
        // comme des carrés dans une fonte qui ne les connaît pas.
        bundle.set_use_isolating(false);
        bundle
            .add_resource(resource)
            .expect("identifiants de textes uniques");
        I18n { lang, bundle }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn text(&self, id: &str) -> String {
        self.format(id, None)
    }

    /// Un décompte accordé : « 0 jeu », « 1 jeu », « 2 jeux ».
    pub fn games_count(&self, count: u64) -> String {
        let mut args = FluentArgs::new();
        args.set("count", count);
        args.set("number", tdj_core::format::number(count, self.lang));
        self.format(msg::GAMES_COUNT, Some(&args))
    }

    /// Un identifiant inconnu s'écrit tel quel : l'écran reste lisible et le
    /// test des catalogues attrape l'oubli.
    fn format(&self, id: &str, args: Option<&FluentArgs>) -> String {
        let Some(pattern) = self.bundle.get_message(id).and_then(|m| m.value()) else {
            return id.to_owned();
        };
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_message_exists_in_both_languages() {
        for lang in [Lang::Fr, Lang::En] {
            let i18n = I18n::new(lang);
            for id in msg::ALL {
                assert!(
                    i18n.bundle.get_message(id).is_some(),
                    "{id} manque en {lang:?}"
                );
            }
        }
    }

    #[test]
    fn both_catalogs_define_the_same_messages() {
        let ids = |source: &str| {
            let mut ids: Vec<String> = source
                .lines()
                .filter(|l| !l.starts_with([' ', '#']) && l.contains('='))
                .map(|l| l.split('=').next().unwrap().trim().to_owned())
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(ids(FR), ids(EN));
    }

    #[test]
    fn messages_format_without_error() {
        for lang in [Lang::Fr, Lang::En] {
            let i18n = I18n::new(lang);
            for id in msg::ALL {
                let pattern = i18n.bundle.get_message(id).unwrap().value().unwrap();
                let mut errors = Vec::new();
                let mut args = FluentArgs::new();
                args.set("count", 2);
                args.set("number", "2");
                i18n.bundle
                    .format_pattern(pattern, Some(&args), &mut errors);
                assert!(errors.is_empty(), "{id} en {lang:?} : {errors:?}");
            }
        }
    }

    #[test]
    fn french_counts_zero_and_one_as_singular() {
        let fr = I18n::new(Lang::Fr);
        assert_eq!(fr.games_count(0), "0\u{a0}jeu");
        assert_eq!(fr.games_count(1), "1\u{a0}jeu");
        assert_eq!(fr.games_count(2), "2\u{a0}jeux");
        assert_eq!(fr.games_count(1_240), "1\u{a0}240\u{a0}jeux");
    }

    #[test]
    fn english_counts_only_one_as_singular() {
        let en = I18n::new(Lang::En);
        assert_eq!(en.games_count(0), "0 games");
        assert_eq!(en.games_count(1), "1 game");
        assert_eq!(en.games_count(1_240), "1,240 games");
    }

    #[test]
    fn tabs_are_named_in_the_language_of_the_app() {
        assert_eq!(I18n::new(Lang::Fr).text(msg::TAB_HISTORY), "Historique");
        assert_eq!(I18n::new(Lang::En).text(msg::TAB_HISTORY), "History");
        assert_eq!(I18n::new(Lang::Fr).text("inconnu"), "inconnu");
    }
}
