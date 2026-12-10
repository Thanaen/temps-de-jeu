//! Ce que le système dit à l'interface au lancement : la langue (FR-015), le
//! premier jour de la semaine (FR-054), le format des heures et le réglage
//! « réduire les animations » (research.md R13).
//!
//! Lu une fois, en global GPUI : les écrans le consultent sans rouvrir la
//! plateforme (sous Linux, la lecture ouvre une connexion D-Bus). L'adaptateur
//! de chaque OS est dans `tdj-platform`. Quand la lecture échoue, il rend
//! l'anglais, le lundi, l'heure sur 24 heures et le mouvement normal.

use gpui::Global;
use tdj_core::format::Lang;
use tdj_core::platform::{HourCycle, RegionalSettings, Weekday};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Env {
    pub lang: Lang,
    /// Premier jour de la semaine : l'Historique commence ses semaines là.
    pub first_weekday: Weekday,
    /// « 20:12 » ou « 8:12 PM ».
    pub hour_cycle: HourCycle,
    /// Mouvement réduit, c'est moins et plus doux, pas zéro (DESIGN.md,
    /// règle 28) : chaque animation lit ce réglage et choisit sa variante.
    pub reduce_motion: bool,
}

impl Global for Env {}

impl Env {
    pub fn detect() -> Env {
        Env::from_regional(&tdj_platform::regional_settings())
    }

    pub fn from_regional(settings: &RegionalSettings) -> Env {
        Env {
            lang: Lang::from_tag(&settings.language),
            first_weekday: settings.first_weekday,
            hour_cycle: settings.hour_cycle,
            reduce_motion: settings.reduce_motion,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(language: &str, reduce_motion: bool) -> RegionalSettings {
        RegionalSettings {
            language: language.to_owned(),
            first_weekday: Weekday::Sunday,
            hour_cycle: HourCycle::H12,
            reduce_motion,
        }
    }

    #[test]
    fn the_os_settings_are_taken_as_they_are() {
        let env = Env::from_regional(&settings("fr-CA", true));
        assert_eq!(env.lang, Lang::Fr);
        assert_eq!(env.first_weekday, Weekday::Sunday);
        assert_eq!(env.hour_cycle, HourCycle::H12);
        assert!(env.reduce_motion);
        let env = Env::from_regional(&settings("de-DE", false));
        assert_eq!(env.lang, Lang::En);
        assert!(!env.reduce_motion);
    }
}
