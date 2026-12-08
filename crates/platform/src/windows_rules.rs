//! Règles des adaptateurs Windows qui ne dépendent pas du système : elles se
//! testent sur les trois OS.

use std::collections::{HashMap, HashSet};

use tdj_core::clock::Timestamp;
use tdj_core::platform::Weekday;

/// Heure de la dernière action au clavier ou à la souris.
///
/// `GetLastInputInfo` donne le compteur `GetTickCount` (millisecondes depuis
/// le démarrage, remis à zéro tous les 49,7 jours) au moment de l'action.
/// L'heure murale qu'on en tire n'est calculée qu'une fois par action : la
/// recalculer à chaque lecture la ferait trembler de quelques millisecondes.
#[derive(Debug, Default)]
pub(crate) struct KeyboardInput {
    last: Option<(u32, Timestamp)>,
}

impl KeyboardInput {
    pub(crate) fn at(&mut self, input_tick: u32, now_tick: u32, now: Timestamp) -> Timestamp {
        match self.last {
            Some((tick, at)) if tick == input_tick => at,
            _ => {
                // Une action « dans le futur » (compteurs lus dans le
                // désordre) donnerait 49 jours d'inactivité : c'est maintenant.
                let idle = Some(now_tick.wrapping_sub(input_tick))
                    .filter(|idle| *idle <= i32::MAX as u32)
                    .unwrap_or(0);
                let at = Timestamp(now.0 - i64::from(idle));
                self.last = Some((input_tick, at));
                at
            }
        }
    }
}

/// Manettes XInput : le système numérote chaque changement d'état d'une
/// manette (`dwPacketNumber`). Un numéro qui change entre deux lectures, ou
/// une manette qui se branche, est une action ; on ne regarde jamais quels
/// boutons ont bougé (FR-042).
#[derive(Debug)]
pub(crate) struct XInputPackets {
    last: [Option<u32>; 4],
}

impl XInputPackets {
    /// Commence l'écoute : la première lecture sert de référence.
    pub(crate) fn new(packets: [Option<u32>; 4]) -> XInputPackets {
        XInputPackets { last: packets }
    }

    /// Vrai si une manette a servi depuis la lecture précédente.
    pub(crate) fn observe(&mut self, packets: [Option<u32>; 4]) -> bool {
        let moved = packets
            .iter()
            .zip(self.last)
            .any(|(now, before)| now.is_some() && *now != before);
        self.last = packets;
        moved
    }
}

/// Un rectangle en pixels d'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// La fenêtre couvre tout son écran (indice de plein écran, research.md R5).
/// Une fenêtre agrandie déborde aussi de son écran : l'appelant l'écarte
/// avant (`IsZoomed`).
pub(crate) fn covers(window: Rect, monitor: Rect) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

/// Valeur de `StartupApproved\Run` : le Gestionnaire des tâches écrit un
/// premier octet impair (`03`) pour une entrée désactivée, pair (`02`, `06`)
/// sinon. Sans valeur, l'entrée est active.
pub(crate) fn startup_approved(value: Option<&[u8]>) -> bool {
    value
        .and_then(|bytes| bytes.first())
        .is_none_or(|first| first % 2 == 0)
}

/// Commande inscrite dans `Run` : l'exécutable entre guillemets, puis ses
/// arguments.
pub(crate) fn run_command(exe: &std::path::Path, args: &[&str]) -> String {
    let mut command = format!("\"{}\"", exe.display());
    for arg in args {
        command.push(' ');
        command.push_str(arg);
    }
    command
}

/// `LOCALE_IFIRSTDAYOFWEEK` : 0 pour lundi … 6 pour dimanche ; lundi à
/// défaut (FR-054).
pub(crate) fn first_weekday(value: u32) -> Weekday {
    match value {
        1 => Weekday::Tuesday,
        2 => Weekday::Wednesday,
        3 => Weekday::Thursday,
        4 => Weekday::Friday,
        5 => Weekday::Saturday,
        6 => Weekday::Sunday,
        _ => Weekday::Monday,
    }
}

/// Première langue d'une liste UTF-16 de noms séparés par des zéros
/// (`GetUserPreferredUILanguages`).
pub(crate) fn first_language(list: &[u16]) -> Option<String> {
    let first = list.split(|c| *c == 0).next()?;
    (!first.is_empty()).then(|| String::from_utf16_lossy(first))
}

/// Un `FILETIME` (centaines de nanosecondes depuis 1601) en heure Unix ;
/// `None` pour zéro ou une date d'avant 1970.
pub(crate) fn filetime_to_timestamp(filetime: u64) -> Option<Timestamp> {
    const UNIX_EPOCH_IN_FILETIME_MS: i64 = 11_644_473_600_000;
    let millis = i64::try_from(filetime / 10_000).ok()? - UNIX_EPOCH_IN_FILETIME_MS;
    (millis > 0).then_some(Timestamp(millis))
}

/// Un processus vu par sa filiation : pid, pid du parent, heure de création.
pub(crate) type Lineage = (u32, u32, Option<Timestamp>);

/// Parmi les processus au compte illisible (`hidden`), ceux qu'on adopte :
/// leur parent est à nous (`ours`) ou adopté, et il a été créé avant eux.
/// Un jeu lancé en administrateur depuis un launcher a pour parent ce
/// launcher.
///
/// Windows réutilise vite les pid, et garde celui d'un parent mort : celui
/// de `winlogon` est un `smss` disparu au démarrage, dont un de nos
/// processus peut reprendre le pid. Le parent né après l'enfant n'est donc
/// pas le sien, et une heure inconnue ne prouve rien. L'appelant garde
/// l'adoption tant que le processus vit, même si son parent s'arrête.
pub(crate) fn adopted(ours: &[Lineage], hidden: &[Lineage]) -> HashSet<u32> {
    let mut born: HashMap<u32, Timestamp> = ours
        .iter()
        .filter_map(|(pid, _, started)| Some((*pid, (*started)?)))
        .collect();
    let mut adopted = HashSet::new();
    loop {
        let before = adopted.len();
        for (pid, parent, started) in hidden {
            let Some(started) = *started else { continue };
            if !adopted.contains(pid) && born.get(parent).is_some_and(|p| *p <= started) {
                adopted.insert(*pid);
                born.insert(*pid, started);
            }
        }
        if adopted.len() == before {
            return adopted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_input_stays_put_until_the_next_one() {
        let mut keyboard = KeyboardInput::default();
        let at = keyboard.at(4_000, 10_000, Timestamp(1_000_000));
        assert_eq!(at, Timestamp(994_000));
        // Le compteur avance par pas de 15,6 ms, l'heure murale au plus fin :
        // la même action garde la même heure.
        assert_eq!(keyboard.at(4_000, 15_016, Timestamp(1_005_003)), at);
        assert_eq!(
            keyboard.at(15_000, 15_016, Timestamp(1_005_003)),
            Timestamp(1_004_987)
        );
        // Une action lue juste après le compteur.
        let mut keyboard = KeyboardInput::default();
        assert_eq!(
            keyboard.at(10_016, 10_000, Timestamp(1_000_000)),
            Timestamp(1_000_000)
        );
        // Au retour à zéro du compteur.
        let mut keyboard = KeyboardInput::default();
        assert_eq!(
            keyboard.at(u32::MAX - 499, 500, Timestamp(1_000_000)),
            Timestamp(999_000)
        );
    }

    #[test]
    fn a_gamepad_acts_when_its_state_changes() {
        let mut pads = XInputPackets::new([Some(10), None, None, None]);
        assert!(!pads.observe([Some(10), None, None, None]));
        assert!(pads.observe([Some(11), None, None, None]));
        // Une manette qui se branche ; une qui se débranche ne compte pas.
        assert!(pads.observe([Some(11), Some(1), None, None]));
        assert!(!pads.observe([Some(11), None, None, None]));
    }

    #[test]
    fn fullscreen_is_a_window_covering_its_monitor() {
        let rect = |left, top, right, bottom| Rect {
            left,
            top,
            right,
            bottom,
        };
        let monitor = rect(1920, 0, 3840, 1080);
        assert!(covers(rect(1920, 0, 3840, 1080), monitor));
        assert!(!covers(rect(1920, 0, 3840, 1040), monitor));
        assert!(!covers(rect(0, 0, 1920, 1080), monitor));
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
            run_command(exe, &["--agent"]),
            r#""C:\Program Files\Temps de Jeu\temps-de-jeu.exe" --agent"#
        );
    }

    #[test]
    fn first_day_of_the_week() {
        assert_eq!(first_weekday(0), Weekday::Monday);
        assert_eq!(first_weekday(5), Weekday::Saturday);
        assert_eq!(first_weekday(6), Weekday::Sunday);
        assert_eq!(first_weekday(99), Weekday::Monday);
    }

    #[test]
    fn display_language_is_the_first_preferred() {
        let list: Vec<u16> = "en-US\0fr-FR\0\0".encode_utf16().collect();
        assert_eq!(first_language(&list).as_deref(), Some("en-US"));
        assert_eq!(first_language(&[0, 0]), None);
        assert_eq!(first_language(&[]), None);
    }

    #[test]
    fn elevated_games_launched_by_our_processes() {
        let t = |s| Some(Timestamp(s));
        // Explorateur (10) → launcher (20) → jeu élevé (30) → son
        // sous-processus élevé (40), listé avant lui ; dwm (60) a pour
        // parent winlogon (50), lui-même enfant d'un smss mort (2).
        let ours = [(10, 1, t(100)), (20, 10, t(200))];
        let hidden = [
            (40, 30, t(400)),
            (30, 20, t(300)),
            (50, 2, t(50)),
            (60, 50, t(60)),
        ];
        let mut owned: Vec<u32> = adopted(&ours, &hidden).into_iter().collect();
        owned.sort_unstable();
        assert_eq!(owned, [30, 40]);
    }

    /// Un de nos processus reprend le pid du smss mort, parent de
    /// winlogon : il est né après lui, ce n'est pas son parent.
    #[test]
    fn a_reused_parent_pid_adopts_nothing() {
        let t = |s| Some(Timestamp(s));
        let ours = [(2, 10, t(900))];
        let hidden = [(50, 2, t(50)), (60, 50, t(60))];
        assert!(adopted(&ours, &hidden).is_empty());
        // Sans heure de création, rien ne prouve la filiation.
        assert!(adopted(&[(20, 10, None)], &[(30, 20, t(300))]).is_empty());
        assert!(adopted(&[(20, 10, t(200))], &[(30, 20, None)]).is_empty());
    }

    #[test]
    fn process_creation_time() {
        // 2023-11-14 22:13:20 UTC.
        assert_eq!(
            filetime_to_timestamp(133_444_736_000_000_000),
            Some(Timestamp(1_700_000_000_000))
        );
        assert_eq!(filetime_to_timestamp(0), None);
    }
}
