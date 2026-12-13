//! Sessions d'un même jeu qui se chevauchent (#110).
//!
//! Avant la règle « une seule session par jeu » (#93), chaque exécutable
//! d'un jeu (son lanceur, son client, son gestionnaire de plantage) ouvrait
//! sa propre session : l'historique déjà enregistré garde ces doublons, qui
//! s'affichent comme des sessions de « moins d'une minute ». Ils sont
//! fusionnés une fois pour toutes ; l'agent n'en écrit plus.

use rusqlite::params;

use crate::{Result, Store};

/// Clé d'`app_state` posée quand l'historique a été nettoyé.
const OVERLAPS_MERGED: &str = "overlapping_sessions_merged_at";

/// Une session close, telle que la fusion la lit.
struct Row {
    id: i64,
    game: i64,
    started_at: i64,
    ended_at: i64,
    active_ms: i64,
    launched_ms: i64,
    degraded: bool,
    local_date: String,
    utc_offset_min: i64,
}

/// Une session fusionnée : la ligne gardée et ce qu'elle devient.
struct Merge<'a> {
    kept: i64,
    started_at: i64,
    ended_at: i64,
    active_ms: i64,
    launched_ms: i64,
    degraded: bool,
    /// Journée de la première ligne : une session compte en entier le jour
    /// où elle commence (Q9).
    first: &'a Row,
    removed: Vec<i64>,
}

/// Sessions d'un même jeu qui se chevauchent, réunies en une seule.
struct Cluster {
    rows: Vec<Row>,
    ended_at: i64,
}

impl Cluster {
    fn new(row: Row) -> Cluster {
        Cluster {
            ended_at: row.ended_at,
            rows: vec![row],
        }
    }

    /// La session garde la ligne qui a mesuré le plus de temps actif (le
    /// client du jeu plutôt que son lanceur), à la première en cas
    /// d'égalité. Elle commence avec la première, au jour de la première,
    /// et finit avec la dernière. Le premier plan n'appartient qu'à un
    /// programme à la fois : les temps actifs s'additionnent sans double
    /// compte.
    fn merged(&self) -> Option<Merge<'_>> {
        if self.rows.len() < 2 {
            return None;
        }
        let kept = self
            .rows
            .iter()
            .max_by_key(|row| (row.active_ms, std::cmp::Reverse((row.started_at, row.id))))?;
        let first = &self.rows[0];
        let span = self.ended_at - first.started_at;
        let launched = self.rows.iter().map(|row| row.launched_ms).max()?.max(span);
        let active = self
            .rows
            .iter()
            .map(|row| row.active_ms)
            .sum::<i64>()
            .min(launched);
        let degraded = self.rows.iter().any(|row| row.degraded);
        let removed = self
            .rows
            .iter()
            .map(|row| row.id)
            .filter(|id| *id != kept.id)
            .collect();
        Some(Merge {
            kept: kept.id,
            started_at: first.started_at,
            ended_at: self.ended_at,
            active_ms: active,
            launched_ms: launched,
            degraded,
            first,
            removed,
        })
    }
}

impl Store {
    /// Fusionne, une seule fois, les sessions closes d'un même jeu qui se
    /// chevauchent. Les sessions en attente de suppression et celles des
    /// programmes non reconnus (sans jeu) ne sont pas touchées. Rend le
    /// nombre de sessions retirées.
    pub fn merge_overlapping_sessions(&mut self, now_ms: i64) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let done: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM app_state WHERE key = ?1)",
            [OVERLAPS_MERGED],
            |row| row.get(0),
        )?;
        if done {
            return Ok(0);
        }
        let rows: Vec<Row> = tx
            .prepare(
                "SELECT id, origin_game_id, started_at, ended_at, active_ms, launched_ms,
                        precision = 'degraded', local_date, utc_offset_min
                 FROM session
                 WHERE origin_game_id IS NOT NULL AND is_open = 0 AND purge_after IS NULL
                 ORDER BY origin_game_id, started_at, id",
            )?
            .query_map([], |row| {
                Ok(Row {
                    id: row.get(0)?,
                    game: row.get(1)?,
                    started_at: row.get(2)?,
                    ended_at: row.get(3)?,
                    active_ms: row.get(4)?,
                    launched_ms: row.get(5)?,
                    degraded: row.get(6)?,
                    local_date: row.get(7)?,
                    utc_offset_min: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut clusters: Vec<Cluster> = Vec::new();
        for row in rows {
            match clusters.last_mut() {
                Some(cluster)
                    if cluster.rows[0].game == row.game && row.started_at < cluster.ended_at =>
                {
                    cluster.ended_at = cluster.ended_at.max(row.ended_at);
                    cluster.rows.push(row);
                }
                _ => clusters.push(Cluster::new(row)),
            }
        }

        let mut removed = 0;
        for merge in clusters.iter().filter_map(Cluster::merged) {
            for id in &merge.removed {
                tx.execute("DELETE FROM session WHERE id = ?1", [id])?;
            }
            tx.execute(
                "UPDATE session
                 SET started_at = ?2, ended_at = ?3, active_ms = ?4, launched_ms = ?5,
                     precision = CASE WHEN ?6 THEN 'degraded' ELSE precision END,
                     local_date = ?7, utc_offset_min = ?8
                 WHERE id = ?1",
                params![
                    merge.kept,
                    merge.started_at,
                    merge.ended_at,
                    merge.active_ms,
                    merge.launched_ms,
                    merge.degraded,
                    merge.first.local_date,
                    merge.first.utc_offset_min,
                ],
            )?;
            removed += merge.removed.len();
        }
        tx.execute(
            "INSERT INTO app_state (key, value) VALUES (?1, ?2)",
            params![OVERLAPS_MERGED, now_ms.to_string()],
        )?;
        tx.commit()?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests;
