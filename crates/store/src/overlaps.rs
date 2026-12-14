//! Sessions d'un même jeu qui se chevauchent (#110).
//!
//! Avant la règle « une seule session par jeu » (#93), chaque exécutable
//! d'un jeu (son lanceur, son client, son gestionnaire de plantage) ouvrait
//! sa propre session : l'historique déjà enregistré garde ces doublons, qui
//! s'affichent comme des sessions de « moins d'une minute ». Un non reconnu
//! promu jeu peut encore en amener (ses sessions rejoignent celles du jeu).
//! La fusion donne le même résultat à chaque passage : l'agent la lance à
//! chaque démarrage.

use rusqlite::{TransactionBehavior, params};
use tdj_core::model::Precision;

use crate::{Result, Store};

/// Une session close, telle que la fusion la lit et l'écrit.
#[derive(Debug, Clone)]
struct Row {
    id: i64,
    game: i64,
    started_at: i64,
    ended_at: i64,
    active_ms: i64,
    launched_ms: i64,
    precision: Precision,
    local_date: String,
    utc_offset_min: i64,
}

/// La session qui réunit `group` (au moins deux lignes, par début croissant).
///
/// Elle garde la ligne qui a mesuré le plus de temps actif (le client du jeu
/// plutôt que son lanceur), la première en cas d'égalité. Elle commence avec
/// la première ligne, au jour de celle-ci (une session compte en entier le
/// jour où elle commence, Q9), et finit avec la dernière. Quand le premier
/// plan est connu, il n'appartient qu'à un programme à la fois : les temps
/// actifs s'additionnent. Mesure dégradée : chaque programme a pu compter
/// le même temps comme actif, seul le plus grand est gardé.
fn merge(group: &[Row]) -> Row {
    let first = &group[0];
    let kept = group
        .iter()
        .min_by_key(|row| std::cmp::Reverse(row.active_ms))
        .unwrap_or(first);
    let ended_at = group
        .iter()
        .map(|row| row.ended_at)
        .max()
        .unwrap_or(first.ended_at);
    // L'horloge murale a pu reculer pendant une session : le temps lancé
    // vient d'une horloge monotone et peut dépasser l'écart des instants.
    let launched_ms = group
        .iter()
        .map(|row| row.launched_ms)
        .fold(ended_at - first.started_at, i64::max);
    let degraded = group.iter().any(|row| row.precision == Precision::Degraded);
    let active_ms = if degraded {
        kept.active_ms
    } else {
        group
            .iter()
            .map(|row| row.active_ms)
            .sum::<i64>()
            .min(launched_ms)
    };
    Row {
        id: kept.id,
        game: first.game,
        started_at: first.started_at,
        ended_at,
        active_ms,
        launched_ms,
        precision: if degraded {
            Precision::Degraded
        } else {
            Precision::Full
        },
        local_date: first.local_date.clone(),
        utc_offset_min: first.utc_offset_min,
    }
}

impl Store {
    /// Fusionne les sessions closes d'un même jeu d'origine qui se
    /// chevauchent. Celles de deux jeux fusionnés restent à part :
    /// « Séparer » rend à chacun les siennes (FR-025). Les sessions en
    /// attente de suppression et celles des programmes non reconnus (sans
    /// jeu) ne sont pas touchées.
    pub fn merge_overlapping_sessions(&mut self) -> Result<()> {
        // Écriture réservée dès le début : la lecture qui précède ne peut
        // pas être périmée par un commit de l'interface entre-temps.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let rows: Vec<Row> = tx
            .prepare(
                "SELECT id, origin_game_id, started_at, ended_at, active_ms, launched_ms,
                        precision, local_date, utc_offset_min
                 FROM session
                 WHERE origin_game_id IS NOT NULL AND is_open = 0 AND purge_after IS NULL
                 ORDER BY origin_game_id, started_at, id",
            )?
            .query_map([], |row| {
                let precision: String = row.get(6)?;
                Ok(Row {
                    id: row.get(0)?,
                    game: row.get(1)?,
                    started_at: row.get(2)?,
                    ended_at: row.get(3)?,
                    active_ms: row.get(4)?,
                    launched_ms: row.get(5)?,
                    precision: Precision::parse(&precision).unwrap_or(Precision::Degraded),
                    local_date: row.get(7)?,
                    utc_offset_min: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut groups: Vec<Vec<Row>> = Vec::new();
        let mut group_end = i64::MIN;
        for row in rows {
            match groups.last_mut() {
                Some(group) if group[0].game == row.game && row.started_at < group_end => {
                    group_end = group_end.max(row.ended_at);
                    group.push(row);
                }
                _ => {
                    group_end = row.ended_at;
                    groups.push(vec![row]);
                }
            }
        }

        for group in groups.iter().filter(|group| group.len() > 1) {
            let merged = merge(group);
            for row in group.iter().filter(|row| row.id != merged.id) {
                tx.execute("DELETE FROM session WHERE id = ?1", [row.id])?;
            }
            tx.execute(
                "UPDATE session
                 SET started_at = ?2, ended_at = ?3, active_ms = ?4, launched_ms = ?5,
                     precision = ?6, local_date = ?7, utc_offset_min = ?8
                 WHERE id = ?1",
                params![
                    merged.id,
                    merged.started_at,
                    merged.ended_at,
                    merged.active_ms,
                    merged.launched_ms,
                    merged.precision.as_str(),
                    merged.local_date,
                    merged.utc_offset_min,
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
