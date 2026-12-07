//! Délai d'annulation des effacements (glossaire de la spec, data-model.md).

use std::time::Duration;

/// Temps pendant lequel l'utilisateur peut annuler un effacement qu'il vient
/// de demander. La spec impose au moins 8 secondes ; c'est la seule valeur
/// du projet, l'interface et l'agent la lisent ici.
pub const UNDO_DELAY: Duration = Duration::from_secs(8);

/// Échéance d'un effacement demandé à `requested_at_ms` (millisecondes UTC).
pub fn purge_deadline(requested_at_ms: i64) -> i64 {
    requested_at_ms + UNDO_DELAY.as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_delay_is_at_least_eight_seconds() {
        assert!(UNDO_DELAY >= Duration::from_secs(8));
    }

    #[test]
    fn deadline_is_request_time_plus_delay() {
        assert_eq!(purge_deadline(1_000), 9_000);
    }
}
