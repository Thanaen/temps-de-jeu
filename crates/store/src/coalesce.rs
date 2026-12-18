//! Sessions d'un même jeu qui se chevauchent ou se suivent de près (#110).
//!
//! Avant la règle « une seule session par jeu » (#93), chaque exécutable
//! d'un jeu (son lanceur, son client, son gestionnaire de plantage) ouvrait
//! sa propre session : l'historique déjà enregistré garde ces doublons, qui
//! s'affichent comme des sessions de « moins d'une minute ». Un non reconnu
//! promu jeu peut encore en amener (ses sessions rejoignent celles du jeu).
//! Un jeu fermé puis relancé presque aussitôt (mise à jour, plantage,
//! lanceur qui redémarre le client) reste aussi une seule session : deux
//! sessions séparées de moins de [`RELAUNCH_GAP`] n'en font qu'une.
//! La fusion donne le même résultat à chaque passage. L'agent la lance à
//! chaque démarrage, et pour le jeu d'une session chaque fois qu'il la clôt :
//! les temps sont alors ceux d'une fusion en une fois, tant qu'aucune ligne
//! ne chevauche une session déjà fusionnée. Sinon (un non reconnu promu jeu
//! qui tournait à côté), la session fusionnée compte comme une seule ligne
//! et ses écarts de relance, moins de 2 minutes chacun, peuvent revenir
//! dans le temps lancé.

use rusqlite::{OptionalExtension, TransactionBehavior, params};
use tdj_core::model::{Precision, SessionId};
use tdj_core::tracker::RELAUNCH_GAP;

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

/// Les sessions closes d'un jeu, que la fusion lit ; les colonnes sont
/// celles de [`row`].
const CLOSED_SESSIONS: &str = "SELECT id, origin_game_id, started_at, ended_at, active_ms,
        launched_ms, precision, local_date, utc_offset_min
     FROM session
     WHERE origin_game_id IS NOT NULL AND is_open = 0 AND purge_after IS NULL";

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let precision = row.get_ref(6)?.as_str()?;
    Ok(Row {
        id: row.get(0)?,
        game: row.get(1)?,
        started_at: row.get(2)?,
        ended_at: row.get(3)?,
        active_ms: row.get(4)?,
        launched_ms: row.get(5)?,
        precision: Precision::parse(precision).unwrap_or(Precision::Degraded),
        local_date: row.get(7)?,
        utc_offset_min: row.get(8)?,
    })
}

/// Les suites de lignes (par début croissant) dont chacune commence moins
/// de `gap` ms après la plus tardive des fins d'avant ; avec un écart nul,
/// les grappes de lignes qui se chevauchent.
fn runs(rows: &[Row], gap: i64) -> impl Iterator<Item = &[Row]> {
    let mut end = rows.first().map_or(i64::MIN, |row| row.ended_at);
    rows.chunk_by(move |_, next| {
        let joins = next.started_at < end.saturating_add(gap);
        end = if joins {
            end.max(next.ended_at)
        } else {
            next.ended_at
        };
        joins
    })
}

/// La session qui réunit `group` (au moins deux lignes, par début croissant).
///
/// Elle garde la ligne qui a mesuré le plus de temps actif (le client du jeu
/// plutôt que son lanceur), la première en cas d'égalité. Elle commence avec
/// la première ligne, au jour de celle-ci (une session compte en entier le
/// jour où elle commence, Q9), et finit avec la dernière. Les temps se
/// comptent par grappe de lignes qui se chevauchent, puis s'additionnent
/// d'une grappe à l'autre : l'écart d'une relance n'est ni lancé ni actif.
fn merge(group: &[Row]) -> Row {
    let first = &group[0];
    let kept = group
        .iter()
        .min_by_key(|row| std::cmp::Reverse(row.active_ms))
        .expect("un groupe a au moins une ligne");
    let ended_at = group.iter().map(|row| row.ended_at).max().expect("idem");
    let times: Vec<Times> = runs(group, 0).map(cluster_times).collect();
    let degraded = group.iter().any(|row| row.precision == Precision::Degraded);
    Row {
        id: kept.id,
        game: first.game,
        started_at: first.started_at,
        ended_at,
        active_ms: times.iter().map(|t| t.active_ms).sum(),
        launched_ms: times.iter().map(|t| t.launched_ms).sum(),
        precision: if degraded {
            Precision::Degraded
        } else {
            Precision::Full
        },
        local_date: first.local_date.clone(),
        utc_offset_min: first.utc_offset_min,
    }
}

struct Times {
    active_ms: i64,
    launched_ms: i64,
}

/// Temps d'une grappe de lignes qui se chevauchent. Une ligne seule garde
/// les siens : déjà fusionnée, elle couvre une relance que son temps lancé
/// ne compte pas. Quand le premier plan est connu, il n'appartient qu'à un
/// programme à la fois : les temps actifs s'additionnent. Mesure dégradée :
/// chaque programme a pu compter le même temps comme actif, seul le plus
/// grand est gardé.
fn cluster_times(cluster: &[Row]) -> Times {
    if let [only] = cluster {
        return Times {
            active_ms: only.active_ms,
            launched_ms: only.launched_ms,
        };
    }
    let first = &cluster[0];
    let ended_at = cluster.iter().map(|row| row.ended_at).max().expect("idem");
    // L'horloge murale a pu reculer pendant une session : le temps lancé
    // vient d'une horloge monotone et peut dépasser l'écart des instants.
    let launched_ms = cluster
        .iter()
        .map(|row| row.launched_ms)
        .fold(ended_at - first.started_at, i64::max);
    let active_ms = if cluster
        .iter()
        .any(|row| row.precision == Precision::Degraded)
    {
        cluster.iter().map(|row| row.active_ms).max().expect("idem")
    } else {
        cluster
            .iter()
            .map(|row| row.active_ms)
            .sum::<i64>()
            .min(launched_ms)
    };
    Times {
        active_ms,
        launched_ms,
    }
}

impl Store {
    /// Fusionne les sessions closes d'un même jeu d'origine qui se
    /// chevauchent ou que sépare moins de [`RELAUNCH_GAP`]. Celles de deux
    /// jeux fusionnés restent à part : « Séparer » rend à chacun les siennes
    /// (FR-025). Les sessions en attente de suppression et celles des
    /// programmes non reconnus (sans jeu) ne sont pas touchées.
    pub fn coalesce_sessions(&mut self) -> Result<()> {
        self.coalesce(None)
    }

    /// La même fusion, pour le seul jeu d'origine de `session` : l'agent la
    /// lance à chaque clôture, une relance rejoint alors la session d'avant.
    /// Limitée à ce jeu pour rester légère à chaque fermeture d'un jeu.
    pub fn coalesce_sessions_after(&mut self, session: SessionId) -> Result<()> {
        let game: Option<i64> = self
            .conn
            .query_row(
                "SELECT origin_game_id FROM session WHERE id = ?1",
                [session.0],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        match game {
            Some(game) => self.coalesce(Some(game)),
            None => Ok(()),
        }
    }

    fn coalesce(&mut self, game: Option<i64>) -> Result<()> {
        // Écriture réservée dès le début : la lecture qui précède ne peut
        // pas être périmée par un commit de l'interface entre-temps.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Un jeu : l'index de son `origin_game_id`. Tous les jeux : un seul
        // parcours de la table. Le tri se fait ici, sans arbre temporaire
        // de SQLite, qui coûtait la moitié du démarrage de l'agent
        // (docs/perf/demarrage-agent.md).
        let mut rows: Vec<Row> = match game {
            Some(game) => {
                let mut statement =
                    tx.prepare(&format!("{CLOSED_SESSIONS} AND origin_game_id = ?1"))?;
                let rows = statement.query_map([game], row)?;
                rows.collect::<rusqlite::Result<_>>()?
            }
            None => {
                let mut statement = tx.prepare(CLOSED_SESSIONS)?;
                let rows = statement.query_map([], row)?;
                rows.collect::<rusqlite::Result<_>>()?
            }
        };
        rows.sort_unstable_by_key(|row| (row.game, row.started_at, row.id));

        let gap = i64::try_from(RELAUNCH_GAP.as_millis()).unwrap_or(i64::MAX);
        let groups = rows
            .chunk_by(|a, b| a.game == b.game)
            .flat_map(|game| runs(game, gap));
        for group in groups.filter(|group| group.len() > 1) {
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
