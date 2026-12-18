//! Métadonnées des jeux (FR-034, FR-035, data-model.md `game_metadata`) :
//! quel jeu demander à sa boutique, et ce qu'elle a rendu.

use rusqlite::{OptionalExtension as _, params};
use tdj_core::model::Launcher;
use tdj_core::tint::CoverTint;

use crate::{GameId, ReadStore, Result, Store};

/// Un échec est retenté au plus une fois par jour (FR-035).
pub const RETRY_AFTER_MS: i64 = 24 * 60 * 60 * 1000;

/// Ce qu'il faut demander pour un jeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataRequest {
    pub game: GameId,
    pub launcher: Launcher,
    pub external_id: String,
}

/// Une jaquette enregistrée dans le dossier `covers`.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedCover {
    pub file: String,
    /// Sa teinte (#115) ; `None` pour une jaquette neutre.
    pub tint: Option<CoverTint>,
}

/// L'issue d'une demande.
#[derive(Debug, Clone, PartialEq)]
pub enum MetadataOutcome {
    /// La boutique a répondu ; nom et jaquette peuvent manquer. Jamais
    /// redemandé (SC-008).
    Fetched {
        official_name: Option<String>,
        cover: Option<SavedCover>,
    },
    /// Cette source ne connaît pas le jeu : elle n'est jamais redemandée.
    /// Le jeu l'est aussitôt à sa source suivante, s'il en a une.
    Unavailable {
        launcher: Launcher,
        external_id: String,
    },
}

impl Store {
    /// Le prochain jeu à demander à l'un des `launchers` : ni fusionné ni
    /// en attente de suppression, jamais demandé, ou dont la dernière
    /// tentative a échoué il y a plus d'un jour (ou plus tard que
    /// maintenant, si l'horloge a reculé). Le plus ancien d'abord ; pour un
    /// jeu connu de plusieurs, le premier de `launchers` qui n'a pas dit
    /// ignorer le jeu.
    pub fn next_metadata_request(
        &self,
        now_ms: i64,
        launchers: &[Launcher],
    ) -> Result<Option<MetadataRequest>> {
        if launchers.is_empty() {
            return Ok(None);
        }
        // Des noms de launcher, constants : rien de l'extérieur dans la requête.
        let names = launchers
            .iter()
            .map(|l| format!("'{}'", l.as_str()))
            .collect::<Vec<_>>();
        let rank = names
            .iter()
            .enumerate()
            .map(|(i, name)| format!("WHEN {name} THEN {i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let row = self
            .conn
            .query_row(
                &format!(
                    "SELECT g.id, s.launcher, s.external_id
                     FROM game g
                     JOIN game_source s ON s.game_id = g.id
                     LEFT JOIN game_metadata md ON md.game_id = g.id
                     WHERE g.merged_into IS NULL AND g.purge_after IS NULL
                       AND s.launcher IN ({}) AND s.metadata_unknown = 0
                       AND (md.game_id IS NULL
                            OR (md.status = 'failed'
                                -- Une tentative datée du futur : l'horloge a
                                -- reculé depuis, on ne l'attend pas.
                                AND (md.last_attempt_at <= ?1 OR md.last_attempt_at > ?2)))
                     ORDER BY g.id, CASE s.launcher {rank} END
                     LIMIT 1",
                    names.join(", ")
                ),
                params![now_ms - RETRY_AFTER_MS, now_ms],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.and_then(|(game, launcher, external_id)| {
            Some(MetadataRequest {
                game: GameId(game),
                launcher: Launcher::parse(&launcher)?,
                external_id,
            })
        }))
    }

    /// Noté avant la requête, comme un échec : un agent arrêté pendant
    /// qu'elle part ne la refait pas avant un jour.
    pub fn note_metadata_attempt(&self, game: GameId, now_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO game_metadata (game_id, status, last_attempt_at)
             VALUES (?1, 'failed', ?2)
             ON CONFLICT (game_id) DO UPDATE
                 SET status = 'failed', last_attempt_at = excluded.last_attempt_at",
            params![game.0, now_ms],
        )?;
        Ok(())
    }

    /// Range la réponse de la boutique. Rend `false` si le jeu a disparu
    /// entre-temps.
    pub fn set_metadata(
        &self,
        game: GameId,
        outcome: &MetadataOutcome,
        now_ms: i64,
    ) -> Result<bool> {
        let (status, official_name, cover) = match outcome {
            MetadataOutcome::Fetched {
                official_name,
                cover,
            } => ("fetched", official_name.as_deref(), cover.as_ref()),
            MetadataOutcome::Unavailable {
                launcher,
                external_id,
            } => return self.set_unknown(game, *launcher, external_id, now_ms),
        };
        let file = cover.map(|cover| cover.file.as_str());
        let (hue, chroma) = cover.map_or((None, None), |cover| tint_columns(cover.tint));
        let changed = self.conn.execute(
            "INSERT INTO game_metadata (game_id, official_name, cover_file, cover_hue, cover_chroma,
                                        status, last_attempt_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7 WHERE EXISTS (SELECT 1 FROM game WHERE id = ?1)
             ON CONFLICT (game_id) DO UPDATE
                 SET official_name = excluded.official_name,
                     cover_file = excluded.cover_file,
                     cover_hue = excluded.cover_hue,
                     cover_chroma = excluded.cover_chroma,
                     status = excluded.status,
                     last_attempt_at = excluded.last_attempt_at",
            params![game.0, official_name, file, hue, chroma, status, now_ms],
        )?;
        Ok(changed > 0)
    }

    /// La source ne connaît pas le jeu : elle est marquée. Le jeu qui a une
    /// autre source est redemandé aussitôt ; sinon, il n'est plus demandé.
    fn set_unknown(
        &self,
        game: GameId,
        launcher: Launcher,
        external_id: &str,
        now_ms: i64,
    ) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let marked = tx.execute(
            "UPDATE game_source SET metadata_unknown = 1
             WHERE game_id = ?1 AND launcher = ?2 AND external_id = ?3",
            params![game.0, launcher.as_str(), external_id],
        )?;
        if marked == 0 {
            // Le jeu a disparu, ou cette source est partie avec une fusion.
            tx.commit()?;
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO game_metadata (game_id, status, last_attempt_at)
             VALUES (?1, 'unavailable', ?2)
             ON CONFLICT (game_id) DO UPDATE
                 SET status = 'unavailable', last_attempt_at = excluded.last_attempt_at",
            params![game.0, now_ms],
        )?;
        tx.execute(
            "DELETE FROM game_metadata
             WHERE game_id = ?1
               AND EXISTS (SELECT 1 FROM game_source
                           WHERE game_id = ?1 AND metadata_unknown = 0)",
            [game.0],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Les jaquettes enregistrées par une version d'avant #115, dont la
    /// teinte reste à lire, par nom de fichier.
    pub fn untinted_covers(&self) -> Result<Vec<String>> {
        Ok(self
            .conn
            .prepare(
                "SELECT cover_file FROM game_metadata
                 WHERE cover_file IS NOT NULL AND cover_chroma IS NULL
                 ORDER BY game_id",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Range la teinte de la jaquette `file`. Sans effet si la base ne la
    /// cite plus : le jeu a disparu ou changé de jaquette entre-temps.
    pub fn set_cover_tint(&self, file: &str, tint: Option<CoverTint>) -> Result<()> {
        let (hue, chroma) = tint_columns(tint);
        self.conn.execute(
            "UPDATE game_metadata SET cover_hue = ?2, cover_chroma = ?3 WHERE cover_file = ?1",
            params![file, hue, chroma],
        )?;
        Ok(())
    }

    /// Les fichiers de jaquette que la base cite encore.
    pub fn cover_files(&self) -> Result<Vec<String>> {
        Ok(self
            .conn
            .prepare("SELECT cover_file FROM game_metadata WHERE cover_file IS NOT NULL")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// `cover_hue` et `cover_chroma` d'une teinte lue : une jaquette neutre a
/// une chroma nulle et pas de teinte.
fn tint_columns(tint: Option<CoverTint>) -> (Option<f64>, Option<f64>) {
    match tint {
        Some(tint) => (Some(tint.hue), Some(tint.chroma)),
        None => (None, Some(0.0)),
    }
}

impl ReadStore {
    /// Le fichier de jaquette de chaque jeu qui en a une, sous son
    /// identifiant et sous celui de chaque jeu fusionné dans le sien : un
    /// jeu fusionné montre la jaquette du jeu qui l'a absorbé.
    pub fn covers(&self) -> Result<Vec<(GameId, String)>> {
        Ok(self
            .conn
            .prepare(
                "SELECT g.id, md.cover_file
                 FROM game g
                 JOIN game_metadata md ON md.game_id = COALESCE(g.merged_into, g.id)
                 WHERE md.cover_file IS NOT NULL",
            )?
            .query_map([], |row| Ok((GameId(row.get(0)?), row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// La teinte de la jaquette de chaque jeu qui en a une colorée (#115),
    /// sous son identifiant et sous celui de chaque jeu fusionné dans le
    /// sien, comme [`ReadStore::covers`]. Un jeu sans jaquette, à jaquette
    /// neutre ou pas encore lue n'y est pas.
    pub fn cover_tints(&self) -> Result<Vec<(GameId, CoverTint)>> {
        Ok(self
            .conn
            .prepare(
                "SELECT g.id, md.cover_hue, md.cover_chroma
                 FROM game g
                 JOIN game_metadata md ON md.game_id = COALESCE(g.merged_into, g.id)
                 WHERE md.cover_file IS NOT NULL AND md.cover_hue IS NOT NULL",
            )?
            .query_map([], |row| {
                Ok((
                    GameId(row.get(0)?),
                    CoverTint {
                        hue: row.get(1)?,
                        chroma: row.get(2)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests;
