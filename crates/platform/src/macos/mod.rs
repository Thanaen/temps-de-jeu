//! Adaptateurs macOS des traits de `tdj_core::platform` (T032, research.md
//! R5, R6, R9, R10). Les processus viennent de [`crate::processes`]
//! (`sysinfo`) ; les règles sans appel système sont dans
//! [`crate::macos_rules`].
//!
//! Le premier plan et les notifications de veille passent par
//! `NSWorkspace`, que le système met à jour par la boucle d'événements du
//! fil principal : l'agent doit la faire tourner (celle de `tao`, pour
//! l'icône de la barre des menus, research.md R10).
//!
//! Les blocs `unsafe` appellent des méthodes qu'`objc2` n'a pas encore
//! auditées : aucune ne prend de pointeur brut. Chaque appel à AppKit passe
//! par un `autoreleasepool`, pour que les objets temporaires du système
//! soient rendus à chaque tour, quel que soit le fil qui interroge.
#![allow(unsafe_code)]

use std::io;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::{
    NSCalendar, NSLocale, NSNotification, NSNotificationCenter, NSObjectProtocol, NSString,
};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use tdj_core::clock::{Clock, SystemClock, Timestamp};
use tdj_core::platform::{
    ActivitySource, Autostart, AutostartState, Foreground, ForegroundSource, LastInput, PowerEvent,
    PowerEvents, Regional, RegionalSettings,
};

use crate::macos_rules::{first_weekday, last_input_at};

/// Processus visibles (`sysinfo`), sous le même nom que les autres
/// adaptateurs de ce module.
pub use crate::processes::SystemProcesses as MacProcesses;

/// Application active (`NSWorkspace.frontmostApplication`), sans
/// autorisation particulière (research.md R5).
#[derive(Debug, Default)]
pub struct MacForeground;

impl ForegroundSource for MacForeground {
    fn current(&mut self) -> Foreground {
        let front = autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .map(|app| app.processIdentifier())
        });
        match front
            .and_then(|pid| u32::try_from(pid).ok())
            .filter(|pid| *pid > 0)
        {
            Some(pid) => Foreground::Process(pid),
            None => Foreground::Other,
        }
    }

    /// Pas d'indice de plein écran sous macOS : il faudrait l'autorisation
    /// d'accessibilité (research.md R5).
    fn is_fullscreen(&mut self, _pid: u32) -> Option<bool> {
        None
    }
}

/// `kCGAnyInputEventType` : toute action au clavier, à la souris ou au
/// trackpad.
const ANY_INPUT: CGEventType = CGEventType(u32::MAX);

/// Dernière action au clavier ou à la souris (état combiné de la session),
/// et aux manettes par `gilrs` pendant qu'un jeu tourne (research.md R6).
#[derive(Debug, Default)]
pub struct MacActivity {
    clock: SystemClock,
    /// Créé à la première écoute et gardé ensuite : `gilrs` ne sait pas
    /// arrêter le fil qui reçoit les événements des manettes.
    gamepads: Option<gilrs::Gilrs>,
    listening: bool,
    last_gamepad: Option<Timestamp>,
}

impl ActivitySource for MacActivity {
    fn last_input(&mut self) -> LastInput {
        let now = self.clock.now();
        let idle = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::CombinedSessionState,
            ANY_INPUT,
        );
        let Some(keyboard) = last_input_at(now, idle) else {
            return LastInput::Unavailable;
        };
        if let Some(gamepads) = &mut self.gamepads {
            // Lus même sans écoute, pour ne pas les laisser s'accumuler.
            let mut acted = false;
            while let Some(event) = gamepads.next_event() {
                acted |= is_action(&event.event);
            }
            if acted && self.listening {
                self.last_gamepad = Some(now);
            }
        }
        LastInput::At(self.last_gamepad.map_or(keyboard, |pad| pad.max(keyboard)))
    }

    fn set_gamepads_enabled(&mut self, enabled: bool) {
        if enabled && self.gamepads.is_none() {
            // Sans retour de force : `gilrs` le servirait par un fil qui se
            // réveille toutes les 50 ms, pour toujours (research.md R6).
            self.gamepads = gilrs::GilrsBuilder::new()
                .with_force_feedback(false)
                .build()
                .ok();
        }
        self.listening = enabled;
    }
}

/// Un bouton ou un stick qui bouge, ou une manette qui se branche ; jamais
/// lequel ni de combien (FR-042). Les manettes déjà branchées arrivent comme
/// `Connected` juste après la création de `gilrs` : une action au lancement
/// du premier jeu, que la personne vient de faire. Les filtres par
/// défaut de `gilrs` ignorent les petits mouvements d'un stick qui dérive.
fn is_action(event: &gilrs::EventType) -> bool {
    use gilrs::EventType::*;
    matches!(
        event,
        ButtonPressed(..) | ButtonReleased(..) | ButtonChanged(..) | AxisChanged(..) | Connected
    )
}

/// Mise en veille et réveil par les notifications de `NSWorkspace`
/// (research.md R9). Ne passe pas d'un fil à l'autre (comme
/// `WindowsPower`) : à créer sur le fil qui l'interroge.
pub struct MacPower {
    center: Retained<NSNotificationCenter>,
    observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    events: Arc<Mutex<Vec<PowerEvent>>>,
}

impl MacPower {
    #[expect(
        clippy::new_without_default,
        reason = "s'abonne aux notifications du système : pas une valeur par défaut"
    )]
    pub fn new() -> MacPower {
        autoreleasepool(|_| MacPower::subscribe())
    }

    fn subscribe() -> MacPower {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        let events = Arc::new(Mutex::new(Vec::new()));
        // SAFETY : noms de notifications fournis par AppKit, valides pendant
        // toute la vie du processus.
        let names = unsafe {
            [
                (NSWorkspaceWillSleepNotification, PowerEvent::Suspending),
                (NSWorkspaceDidWakeNotification, PowerEvent::Resumed),
            ]
        };
        let observers = names
            .into_iter()
            .map(|(name, event)| {
                let events = Arc::clone(&events);
                let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                    events
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push(event);
                });
                // SAFETY : le bloc ne garde que `events`, partagé et
                // verrouillé ; l'observateur est retiré dans `drop`.
                unsafe {
                    center.addObserverForName_object_queue_usingBlock(
                        Some(name),
                        None,
                        None,
                        &block,
                    )
                }
            })
            .collect();
        MacPower {
            center,
            observers,
            events,
        }
    }
}

impl std::fmt::Debug for MacPower {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacPower")
            .field("observers", &self.observers.len())
            .finish_non_exhaustive()
    }
}

impl Drop for MacPower {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            for observer in &self.observers {
                let observer: &AnyObject = (**observer).as_ref();
                // SAFETY : chaque observateur vient de `new` sur ce centre.
                unsafe { self.center.removeObserver(observer) };
            }
        });
    }
}

impl PowerEvents for MacPower {
    fn drain(&mut self) -> Vec<PowerEvent> {
        std::mem::take(
            &mut *self
                .events
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

/// Démarrage à l'ouverture de session (FR-001) : un agent de lancement
/// (`SMAppService.agent(plistName:)`) dont le fichier `.plist` est livré dans
/// le paquet de l'app (`Contents/Library/LaunchAgents/`) et lance
/// l'exécutable avec `--agent`. `SMAppService.mainApp` ouvrirait la fenêtre
/// à chaque ouverture de session (research.md R10, note macOS).
#[derive(Debug, Clone)]
pub struct MacAutostart {
    plist_name: String,
}

impl MacAutostart {
    pub fn new(plist_name: &str) -> MacAutostart {
        MacAutostart {
            plist_name: plist_name.to_owned(),
        }
    }

    fn service(&self) -> Retained<SMAppService> {
        // SAFETY : méthode non auditée par `objc2`, qui ne prend qu'une
        // chaîne ; l'objet rendu ne fait rien tant qu'on ne l'inscrit pas.
        unsafe { SMAppService::agentServiceWithPlistName(&NSString::from_str(&self.plist_name)) }
    }

    fn status(service: &SMAppService) -> SMAppServiceStatus {
        // SAFETY : méthode non auditée par `objc2`, sans argument.
        unsafe { service.status() }
    }
}

impl Autostart for MacAutostart {
    /// Sans effet si l'agent est déjà inscrit, ou désactivé par la personne
    /// (FR-016) : le système refuserait alors l'inscription par une erreur.
    fn register(&self) -> io::Result<()> {
        autoreleasepool(|_| {
            let service = self.service();
            match MacAutostart::status(&service) {
                SMAppServiceStatus::Enabled | SMAppServiceStatus::RequiresApproval => Ok(()),
                // SAFETY : méthode non auditée par `objc2`, sans argument ;
                // l'erreur est rendue, pas levée.
                _ => unsafe { service.registerAndReturnError() }
                    .map_err(|error| io::Error::other(error.localizedDescription().to_string())),
            }
        })
    }

    /// Désactivé dans Réglages Système → Ouverture : `RequiresApproval`.
    /// `NotFound` (fichier `.plist` absent du paquet, une erreur de
    /// livraison) compte comme non inscrit : `register` la fait remonter.
    fn state(&self) -> AutostartState {
        match autoreleasepool(|_| MacAutostart::status(&self.service())) {
            SMAppServiceStatus::Enabled => AutostartState::Enabled,
            SMAppServiceStatus::RequiresApproval => AutostartState::DisabledByUser,
            _ => AutostartState::NotRegistered,
        }
    }
}

/// Langue préférée, premier jour de la semaine (FR-054) et mouvement réduit.
#[derive(Debug, Default)]
pub struct MacRegional;

impl Regional for MacRegional {
    fn current(&self) -> RegionalSettings {
        autoreleasepool(|_| {
            let language = NSLocale::preferredLanguages()
                .firstObject()
                .map(|language| language.to_string())
                .unwrap_or_else(|| "en-US".to_owned());
            RegionalSettings {
                language,
                first_weekday: first_weekday(NSCalendar::currentCalendar().firstWeekday()),
                reduce_motion: NSWorkspace::sharedWorkspace()
                    .accessibilityDisplayShouldReduceMotion(),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_answers() {
        let _ = MacForeground.current();
    }

    #[test]
    fn last_input_answers() {
        let mut activity = MacActivity::default();
        activity.set_gamepads_enabled(true);
        match activity.last_input() {
            LastInput::At(at) => assert!(at <= SystemClock::new().now()),
            LastInput::Unavailable => panic!("CGEventSourceSecondsSinceLastEventType"),
        }
        activity.set_gamepads_enabled(false);
        let _ = activity.last_input();
    }

    /// Les boutons et les sticks portent un code que seul `gilrs` sait
    /// fabriquer : ils se vérifient sur le matériel (T033).
    #[test]
    fn gamepad_actions() {
        use gilrs::EventType;
        assert!(is_action(&EventType::Connected));
        assert!(!is_action(&EventType::Disconnected));
        assert!(!is_action(&EventType::Dropped));
    }

    /// Sans file d'attente, le centre appelle les observateurs pendant
    /// l'envoi : pas besoin de boucle d'événements.
    fn post(name: &NSString) {
        autoreleasepool(|_| {
            // SAFETY : méthode non auditée par `objc2`, sans objet joint.
            unsafe {
                NSWorkspace::sharedWorkspace()
                    .notificationCenter()
                    .postNotificationName_object(name, None)
            }
        });
    }

    #[test]
    fn sleep_and_wake_are_seen_then_forgotten() {
        let mut power = MacPower::new();
        assert!(power.drain().is_empty());
        // SAFETY : noms fournis par AppKit.
        let (sleep, wake) = unsafe {
            (
                NSWorkspaceWillSleepNotification,
                NSWorkspaceDidWakeNotification,
            )
        };
        post(sleep);
        post(wake);
        assert_eq!(power.drain(), [PowerEvent::Suspending, PowerEvent::Resumed]);
        assert!(power.drain().is_empty());

        let events = Arc::downgrade(&power.events);
        drop(power);
        post(sleep);
        assert!(events.upgrade().is_none(), "observateur encore inscrit");
    }

    /// Hors d'un paquet d'app, le service n'existe pas : ni inscrit, ni
    /// désactivé.
    #[test]
    fn autostart_outside_a_bundle() {
        let autostart = MacAutostart::new("org.example.absent.plist");
        assert_eq!(autostart.state(), AutostartState::NotRegistered);
        assert!(autostart.register().is_err());
    }

    #[test]
    fn regional_settings() {
        let settings = MacRegional.current();
        assert!(settings.language.contains(char::is_alphabetic));
    }
}
