//! Règles des adaptateurs Windows qui ne dépendent pas du système : elles se
//! testent sur les trois OS.

use tdj_core::platform::Weekday;

/// Millisecondes depuis la dernière action, d'après deux lectures de
/// `GetTickCount`, qui revient à zéro tous les 49,7 jours.
pub(crate) fn idle_millis(now_tick: u32, last_input_tick: u32) -> u32 {
    now_tick.wrapping_sub(last_input_tick)
}

/// Un rectangle `(gauche, haut, droite, bas)` en pixels d'écran.
pub(crate) type Rect = (i32, i32, i32, i32);

/// La fenêtre couvre tout son écran (indice de plein écran, research.md R5).
/// Une fenêtre sans bordure déborde souvent de quelques pixels.
pub(crate) fn covers(window: Rect, monitor: Rect) -> bool {
    window.0 <= monitor.0 && window.1 <= monitor.1 && window.2 >= monitor.2 && window.3 >= monitor.3
}

/// Valeur de `StartupApproved\Run` : le Gestionnaire des tâches écrit un
/// premier octet impair (`03`) pour une entrée désactivée, pair (`02`, `06`)
/// sinon. Sans valeur, l'entrée est active.
pub(crate) fn startup_approved(value: Option<&[u8]>) -> bool {
    value
        .and_then(|bytes| bytes.first())
        .is_none_or(|first| first % 2 == 0)
}

/// Commande inscrite dans `Run` : l'agent, depuis l'exécutable de l'app.
pub(crate) fn run_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --agent", exe.display())
}

/// `LOCALE_IFIRSTDAYOFWEEK` : `0` pour lundi … `6` pour dimanche ; lundi à
/// défaut (FR-054).
pub(crate) fn first_weekday(value: &str) -> Weekday {
    match value.trim_matches(|c: char| c == '\0' || c.is_whitespace()) {
        "1" => Weekday::Tuesday,
        "2" => Weekday::Wednesday,
        "3" => Weekday::Thursday,
        "4" => Weekday::Friday,
        "5" => Weekday::Saturday,
        "6" => Weekday::Sunday,
        _ => Weekday::Monday,
    }
}

/// Manettes XInput : le système numérote chaque changement d'état d'une
/// manette (`dwPacketNumber`). Un numéro qui change entre deux lectures, ou
/// une manette qui se branche, est une action ; on ne regarde jamais quels
/// boutons ont bougé (FR-042).
#[derive(Debug, Default)]
pub(crate) struct Gamepads {
    last: Option<[Option<u32>; 4]>,
}

impl Gamepads {
    /// `packets` : numéro de chaque manette branchée. Vrai si une manette a
    /// servi depuis la lecture précédente ; la première lecture ne sert que
    /// de référence.
    pub(crate) fn observe(&mut self, packets: [Option<u32>; 4]) -> bool {
        let moved = self.last.is_some_and(|last| {
            packets
                .iter()
                .zip(last)
                .any(|(now, before)| now.is_some() && *now != before)
        });
        self.last = Some(packets);
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_time_across_the_tick_wrap() {
        assert_eq!(idle_millis(10_000, 4_000), 6_000);
        assert_eq!(idle_millis(500, u32::MAX - 499), 1_000);
        assert_eq!(idle_millis(7, 7), 0);
    }

    #[test]
    fn fullscreen_is_a_window_covering_its_monitor() {
        let monitor = (1920, 0, 3840, 1080);
        assert!(covers((1920, 0, 3840, 1080), monitor));
        assert!(covers((1912, -8, 3848, 1088), monitor));
        assert!(!covers((1920, 0, 3840, 1040), monitor));
        assert!(!covers((0, 0, 1920, 1080), monitor));
    }

    #[test]
    fn startup_disabled_by_the_task_manager() {
        assert!(startup_approved(None));
        assert!(startup_approved(Some(&[])));
        assert!(startup_approved(Some(&[2, 0, 0, 0])));
        assert!(startup_approved(Some(&[6, 0, 0, 0])));
        assert!(!startup_approved(Some(&[
            3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8
        ])));
        assert!(!startup_approved(Some(&[7])));
    }

    #[test]
    fn run_command_quotes_the_path() {
        let exe = std::path::Path::new(r"C:\Program Files\Temps de Jeu\temps-de-jeu.exe");
        assert_eq!(
            run_command(exe),
            r#""C:\Program Files\Temps de Jeu\temps-de-jeu.exe" --agent"#
        );
    }

    #[test]
    fn first_day_of_the_week() {
        assert_eq!(first_weekday("0"), Weekday::Monday);
        assert_eq!(first_weekday("6"), Weekday::Sunday);
        assert_eq!(first_weekday("5\0"), Weekday::Saturday);
        assert_eq!(first_weekday(""), Weekday::Monday);
    }

    #[test]
    fn a_gamepad_acts_when_its_state_changes() {
        let mut pads = Gamepads::default();
        assert!(!pads.observe([Some(10), None, None, None]));
        assert!(!pads.observe([Some(10), None, None, None]));
        assert!(pads.observe([Some(11), None, None, None]));
        // Une manette qui se branche ; une qui se débranche ne compte pas.
        assert!(pads.observe([Some(11), Some(1), None, None]));
        assert!(!pads.observe([Some(11), None, None, None]));
        // Après une pause d'écoute, on repart d'une nouvelle référence.
        let mut pads = Gamepads::default();
        assert!(!pads.observe([Some(99), None, None, None]));
    }
}
