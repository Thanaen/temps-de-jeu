//! Export de l'historique en CSV et en JSON (FR-031, contracts/export.md).
//!
//! L'export reprend ce que les écrans comptent : les sessions comptées
//! ([`COUNTED_FROM`]), chacune sous le jeu qui l'affiche (le jeu où le sien a
//! été fusionné, sinon le sien), et les temps d'avant le suivi des mêmes
//! jeux. Rien de ce qui attend d'être effacé, ni les sessions des programmes
//! non reconnus. Tout est lu dans une seule transaction de lecture : les
//! fichiers d'un même export s'accordent entre eux.

use std::collections::HashMap;

use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};
use serde_json::json;
use tdj_core::model::GameId;

use crate::counted::{COUNTED_FROM, GAME_NAME, awaits_erasure};
use crate::stats::timestamp;
use crate::{ReadStore, Result};

/// Le jeu `t` est visible : ni fusionné dans un autre, ni en attente
/// d'effacement. Jeux, sessions et temps d'avant le suivi de l'export s'y
/// rapportent tous, pour qu'aucune ligne ne cite un jeu absent.
const VISIBLE: &str = concat!("t.merged_into IS NULL AND NOT ", awaits_erasure!("t"));

/// Fichier JSON de l'export.
const JSON_FILE: &str = "temps-de-jeu.json";
/// Fichier CSV des sessions.
const SESSIONS_CSV_FILE: &str = "temps-de-jeu-sessions.csv";
/// Fichier CSV des temps d'avant le suivi.
const PRIOR_TIME_CSV_FILE: &str = "temps-de-jeu-temps-anterieur.csv";

/// Version du format JSON : elle augmente à chaque changement incompatible.
const JSON_VERSION: u32 = 1;

/// Les deux formats de l'export (contracts/export.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Deux fichiers : les sessions, et les temps d'avant le suivi.
    Csv,
    /// Un fichier.
    Json,
}

/// Tout ce qu'un export écrit, lu d'un coup. Chaque session et chaque temps
/// d'avant le suivi appartient à l'un de ses jeux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// Les jeux visibles, par identifiant croissant.
    games: Vec<ExportedGame>,
    /// Les sessions comptées, de la plus ancienne à la plus récente.
    sessions: Vec<ExportedSession>,
    /// Les temps d'avant le suivi, par jeu puis par launcher.
    prior_time: Vec<ExportedPriorTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExportedGame {
    id: GameId,
    name: String,
    /// `(launcher, identifiant)` du jeu et des jeux fusionnés dans le sien.
    sources: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExportedSession {
    /// Le jeu qui l'affiche.
    game_id: GameId,
    start: Timestamp,
    end: Timestamp,
    /// Le décalage local au début de la session, en minutes.
    utc_offset_min: i32,
    /// `AAAA-MM-JJ`, le jour où elle compte.
    local_date: String,
    active_ms: i64,
    launched_ms: i64,
    /// Forme texte de `Detection` (`launcher:steam`, `catalog`…).
    detection: String,
    /// `full` ou `degraded`.
    precision: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExportedPriorTime {
    game_id: GameId,
    launcher: String,
    total_ms: i64,
    imported_at: Timestamp,
}

impl ReadStore {
    /// Il y a quelque chose à exporter : au moins un jeu visible. Les
    /// sessions et les temps d'avant le suivi appartiennent toujours à un
    /// jeu.
    pub fn has_export(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM game t WHERE {VISIBLE})"),
            [],
            |row| row.get(0),
        )?)
    }

    /// L'historique à exporter.
    pub fn export(&self) -> Result<Export> {
        let snapshot = self.conn.unchecked_transaction()?;
        let export = Export {
            games: self.exported_games()?,
            sessions: self.exported_sessions()?,
            prior_time: self.exported_prior_time()?,
        };
        snapshot.commit()?;
        Ok(export)
    }

    fn exported_games(&self) -> Result<Vec<ExportedGame>> {
        let mut sources: HashMap<GameId, Vec<(String, String)>> = HashMap::new();
        let mut statement = self.conn.prepare(&format!(
            "SELECT COALESCE(g.merged_into, g.id), s.launcher, s.external_id
             FROM game_source s JOIN game g ON g.id = s.game_id
             WHERE NOT {ERASING}
             ORDER BY 1, s.launcher, s.external_id",
            ERASING = awaits_erasure!("g")
        ))?;
        let rows = statement.query_map([], |row| {
            Ok((GameId(row.get(0)?), row.get(1)?, row.get(2)?))
        })?;
        for row in rows {
            let (game, launcher, external_id) = row?;
            sources
                .entry(game)
                .or_default()
                .push((launcher, external_id));
        }
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.id, {GAME_NAME}
             FROM game t LEFT JOIN game_metadata md ON md.game_id = t.id
             WHERE {VISIBLE}
             ORDER BY t.id"
        ))?;
        let rows = statement.query_map([], |row| Ok((GameId(row.get(0)?), row.get(1)?)))?;
        let mut games = Vec::new();
        for row in rows {
            let (id, name) = row?;
            let sources = sources.remove(&id).unwrap_or_default();
            games.push(ExportedGame { id, name, sources });
        }
        Ok(games)
    }

    fn exported_sessions(&self) -> Result<Vec<ExportedSession>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.id, s.started_at, s.ended_at, s.utc_offset_min, s.local_date,
                    s.active_ms, s.launched_ms, s.detection, s.precision
             {COUNTED_FROM} AND {VISIBLE}
             ORDER BY s.started_at, s.id"
        ))?;
        let rows = statement.query_map([], |row| {
            Ok(ExportedSession {
                game_id: GameId(row.get(0)?),
                start: timestamp(row.get(1)?, 1)?,
                end: timestamp(row.get(2)?, 2)?,
                utc_offset_min: row.get(3)?,
                local_date: row.get(4)?,
                active_ms: row.get(5)?,
                launched_ms: row.get(6)?,
                detection: row.get(7)?,
                precision: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Les temps d'avant le suivi, sous le jeu qui les affiche : deux jeux
    /// fusionnés importés du même launcher n'en font qu'un, additionné,
    /// comme dans Jeux.
    fn exported_prior_time(&self) -> Result<Vec<ExportedPriorTime>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.id, p.launcher, SUM(p.total_ms), MAX(p.imported_at)
             FROM prior_time p
             JOIN game g ON g.id = p.game_id
             JOIN game t ON t.id = COALESCE(g.merged_into, g.id)
             WHERE g.purge_after IS NULL AND {VISIBLE}
             GROUP BY t.id, p.launcher
             ORDER BY t.id, p.launcher"
        ))?;
        let rows = statement.query_map([], |row| {
            Ok(ExportedPriorTime {
                game_id: GameId(row.get(0)?),
                launcher: row.get(1)?,
                total_ms: row.get(2)?,
                imported_at: timestamp(row.get(3)?, 3)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

impl Export {
    /// Rien à exporter : aucun jeu, donc ni session ni temps d'avant le
    /// suivi.
    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }

    /// Les fichiers de l'export au format `format`, nom et contenu, exporté
    /// à `now` : ses instants sans session prennent ce fuseau.
    pub fn files(&self, format: Format, now: &ZonedDateTime) -> Vec<(&'static str, String)> {
        match format {
            Format::Csv => vec![
                (SESSIONS_CSV_FILE, self.sessions_csv()),
                (PRIOR_TIME_CSV_FILE, self.prior_time_csv(now.time_zone())),
            ],
            Format::Json => vec![(JSON_FILE, self.json(now))],
        }
    }

    /// `temps-de-jeu.json`, exporté à `now`.
    fn json(&self, now: &ZonedDateTime) -> String {
        let tz = now.time_zone();
        let games: Vec<_> = self
            .games
            .iter()
            .map(|game| {
                let sources: Vec<_> = game
                    .sources
                    .iter()
                    .map(|(launcher, id)| json!({"launcher": launcher, "external_id": id}))
                    .collect();
                json!({"id": game.id.0, "name": game.name, "sources": sources})
            })
            .collect();
        let sessions: Vec<_> = self
            .sessions
            .iter()
            .map(|s| {
                json!({
                    "game_id": s.game_id.0,
                    "start": at_offset(s.start, s.utc_offset_min),
                    "end": at_offset(s.end, s.utc_offset_min),
                    "local_date": s.local_date,
                    "active_seconds": seconds(s.active_ms),
                    "launched_seconds": seconds(s.launched_ms),
                    "detection": s.detection,
                    "precision": s.precision,
                })
            })
            .collect();
        let prior_time: Vec<_> = self
            .prior_time
            .iter()
            .map(|p| {
                json!({
                    "game_id": p.game_id.0,
                    "launcher": p.launcher,
                    "total_seconds": seconds(p.total_ms),
                    "imported_at": in_zone(p.imported_at, tz),
                })
            })
            .collect();
        let document = json!({
            "format": "temps-de-jeu-export",
            "version": JSON_VERSION,
            "exported_at": iso(now),
            "games": games,
            "sessions": sessions,
            "prior_time": prior_time,
        });
        let mut text = serde_json::to_string_pretty(&document).expect("JSON sérialisable");
        text.push('\n');
        text
    }

    /// `temps-de-jeu-sessions.csv`.
    fn sessions_csv(&self) -> String {
        let names = self.names();
        let mut csv = Csv::new(&[
            "game",
            "start",
            "end",
            "local_date",
            "active_seconds",
            "launched_seconds",
            "detection",
            "precision",
        ]);
        for s in &self.sessions {
            csv.row(&[
                names[&s.game_id],
                &at_offset(s.start, s.utc_offset_min),
                &at_offset(s.end, s.utc_offset_min),
                &s.local_date,
                &seconds(s.active_ms).to_string(),
                &seconds(s.launched_ms).to_string(),
                &s.detection,
                &s.precision,
            ]);
        }
        csv.finish()
    }

    /// `temps-de-jeu-temps-anterieur.csv`, ses instants dans `tz`.
    fn prior_time_csv(&self, tz: &TimeZone) -> String {
        let names = self.names();
        let mut csv = Csv::new(&["game", "launcher", "total_seconds", "imported_at"]);
        for p in &self.prior_time {
            csv.row(&[
                names[&p.game_id],
                &p.launcher,
                &seconds(p.total_ms).to_string(),
                &in_zone(p.imported_at, tz),
            ]);
        }
        csv.finish()
    }

    /// Le nom de chaque jeu, pour les fichiers CSV.
    fn names(&self) -> HashMap<GameId, &str> {
        self.games
            .iter()
            .map(|game| (game.id, game.name.as_str()))
            .collect()
    }
}

/// Un tableau CSV : UTF-8 avec BOM, pour qu'un tableur l'ouvre bien,
/// virgules, fins de ligne CRLF (RFC 4180).
struct Csv(String);

impl Csv {
    fn new(header: &[&str]) -> Csv {
        let mut csv = Csv(String::from('\u{feff}'));
        csv.row(header);
        csv
    }

    fn row(&mut self, fields: &[&str]) {
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                self.0.push(',');
            }
            self.0.push_str(&csv_field(field));
        }
        self.0.push_str("\r\n");
    }

    fn finish(self) -> String {
        self.0
    }
}

/// Un champ CSV. Un texte qu'un tableur lirait comme une formule (`=`, `+`,
/// `-`, `@` en tête) prend une apostrophe devant : un nom de jeu peut venir
/// d'un exécutable ou d'une boutique. Les guillemets protègent virgules,
/// guillemets et retours à la ligne, et le point-virgule, séparateur d'un
/// tableur en français : `x;=1` n'y devient pas deux cellules dont une
/// formule.
fn csv_field(field: &str) -> String {
    let guarded = if field.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{field}")
    } else {
        field.to_owned()
    };
    if guarded.contains([',', ';', '"', '\r', '\n']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// Des millisecondes en secondes entières, arrondies vers le bas.
fn seconds(ms: i64) -> i64 {
    ms.max(0) / 1000
}

/// ISO 8601 à la seconde, avec le décalage.
fn iso(at: &ZonedDateTime) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// L'instant avec le décalage local de sa session.
fn at_offset(at: Timestamp, utc_offset_min: i32) -> String {
    let offset = Offset::from_seconds(utc_offset_min * 60).unwrap_or(Offset::UTC);
    iso(&at.to_zoned_datetime(TimeZone::fixed(offset)))
}

/// L'instant dans le fuseau `tz`.
fn in_zone(at: Timestamp, tz: &TimeZone) -> String {
    iso(&at.to_zoned_datetime(tz.clone()))
}

#[cfg(test)]
mod tests;
