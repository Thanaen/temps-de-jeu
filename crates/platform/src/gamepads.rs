//! Manettes par `gilrs` sous macOS (IOKit) et Linux (evdev), research.md R6.
//! Windows lit XInput directement (`windows_rules::Gamepads`).

use tdj_core::clock::Timestamp;

/// Dernière action à la manette, datée au sondage : 5 s de retard au plus,
/// sans effet sur le seuil d'inactivité de 5 minutes.
#[derive(Debug, Default)]
pub(crate) struct Gamepads {
    /// Créé à la première écoute et gardé ensuite : `gilrs` ne sait pas
    /// arrêter le fil qui attend les manettes branchées.
    gilrs: Option<gilrs::Gilrs>,
    listening: bool,
    last: Option<Timestamp>,
}

impl Gamepads {
    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if enabled && self.gilrs.is_none() {
            // Sans retour de force : `gilrs` le servirait par un fil qui se
            // réveille toutes les 50 ms, pour toujours.
            self.gilrs = gilrs::GilrsBuilder::new()
                .with_force_feedback(false)
                .build()
                .ok();
        }
        self.listening = enabled;
    }

    pub(crate) fn last_action(&mut self, now: Timestamp) -> Option<Timestamp> {
        if let Some(gilrs) = &mut self.gilrs {
            // Lus même sans écoute, pour ne pas les laisser s'accumuler.
            let mut acted = false;
            while let Some(event) = gilrs.next_event() {
                acted |= is_action(&event.event);
            }
            if acted && self.listening {
                self.last = Some(now);
            }
        }
        self.last
    }
}

/// Un bouton ou un stick qui bouge, ou une manette qui se branche ; jamais
/// lequel ni de combien (FR-042). Les filtres par défaut de `gilrs` ignorent
/// les petits mouvements d'un stick qui dérive. Sous macOS, les manettes déjà
/// branchées arrivent comme `Connected` juste après la création de `gilrs` :
/// une action au lancement du premier jeu, que la personne vient de faire.
fn is_action(event: &gilrs::EventType) -> bool {
    use gilrs::EventType::*;
    matches!(
        event,
        ButtonPressed(..) | ButtonReleased(..) | ButtonChanged(..) | AxisChanged(..) | Connected
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les boutons et les sticks portent un code que seul `gilrs` sait
    /// fabriquer : ils se vérifient sur le matériel (T031, T033).
    #[test]
    fn gamepad_actions() {
        use gilrs::EventType;
        assert!(is_action(&EventType::Connected));
        assert!(!is_action(&EventType::Disconnected));
        assert!(!is_action(&EventType::Dropped));
    }

    #[test]
    fn no_action_before_listening() {
        let mut pads = Gamepads::default();
        assert_eq!(pads.last_action(Timestamp(1)), None);
        pads.set_enabled(true);
        pads.set_enabled(false);
        assert_eq!(pads.last_action(Timestamp(2)), None);
    }
}
