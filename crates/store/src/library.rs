//! La bibliothèque : tous les jeux suivis, pour l'onglet Jeux (T051,
//! FR-013).
//!
//! Un jeu fusionné dans un autre n'y est pas : son temps, son temps d'avant
//! le suivi et son nom passent au jeu où il a été fusionné. Un jeu en cours
//! d'effacement n'y est pas non plus. Le temps est le temps actif des
//! sessions comptées, comme sur l'accueil ; le temps importé des launchers
//! reste à part (FR-032).

use std::cmp::Reverse;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::DateTime;
use tdj_core::format::search_key;
use tdj_core::model::GameId;

use crate::counted::{GAME_NAME, awaits_erasure};
use crate::stats::{millis, timestamp, wall_time};
use crate::{ReadStore, Result};

/// Un jeu de la bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryGame {
    pub id: GameId,
    pub name: String,
    /// Temps actif de toutes ses sessions comptées.
    pub active: Duration,
    /// Sa dernière session, `None` s'il n'en a aucune.
    pub last_session: Option<LastSession>,
    /// Temps importé des launchers, à part (FR-032).
    pub before_tracking: Duration,
    /// Les jeux fusionnés dans celui-ci : la recherche les trouve aussi par
    /// leur nom (design-system.md, « Défaire une fusion »).
    pub absorbed: Vec<AbsorbedGame>,
}

/// Un jeu fusionné dans un autre : « Séparer » le vise par son identifiant
/// et le nomme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbsorbedGame {
    pub id: GameId,
    /// Son nom à lui, pas celui du jeu qui l'a absorbé.
    pub name: String,
}

/// Début d'une dernière session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LastSession {
    /// L'instant : l'ordre des sessions, même jouées sous deux fuseaux.
    pub at: Timestamp,
    /// L'heure murale où elle a commencé : ce que l'écran écrit.
    pub wall: DateTime,
}

/// Les deux tris de l'onglet Jeux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryOrder {
    /// Du plus joué au moins joué.
    #[default]
    Time,
    /// De la session la plus récente à la plus ancienne, les jeux sans
    /// session à la fin.
    LastSession,
}

impl LibraryOrder {
    /// À égalité, par nom sans casse ni accents (« Écho » avant « Fable »),
    /// puis par identifiant : l'ordre ne change pas d'une lecture à l'autre.
    pub fn sort(self, games: &mut [LibraryGame]) {
        match self {
            LibraryOrder::Time => games.sort_by_cached_key(|game| {
                (Reverse(game.active), search_key(&game.name), game.id.0)
            }),
            LibraryOrder::LastSession => games.sort_by_cached_key(|game| {
                (
                    Reverse(game.last_session.map(|last| last.at)),
                    search_key(&game.name),
                    game.id.0,
                )
            }),
        }
    }
}

/// Temps actif et dernière session de sessions comptées.
#[derive(Debug, Clone, Copy, Default)]
struct Played {
    active_ms: i64,
    /// Début (instant) et décalage local, en minutes, de la plus récente.
    last: Option<(i64, i64)>,
}

impl Played {
    fn add(&mut self, active_ms: i64, at: i64, offset: i64) {
        self.merge(Played {
            active_ms,
            last: Some((at, offset)),
        });
    }

    /// À égalité de début, la première lue reste.
    fn merge(&mut self, other: Played) {
        self.active_ms = self.active_ms.saturating_add(other.active_ms);
        if let Some(last) = other.last
            && self.last.is_none_or(|(at, _)| last.0 > at)
        {
            self.last = Some(last);
        }
    }
}

/// Table par jeu. Le hachage par défaut, conçu pour résister à des clés
/// choisies par un attaquant, prenait 20 % de la lecture ; ces identifiants
/// viennent de la base (docs/perf/bibliotheque.md).
type ById<V> = HashMap<GameId, V, BuildHasherDefault<IdHasher>>;

#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    /// Multiplication par une constante impaire (Fibonacci, comme FxHash) :
    /// des identifiants qui se suivent gardent des bits bas distincts, qui
    /// choisissent la case, et remplissent les 7 bits hauts, qui la
    /// confirment. `GameId` arrive ici par `write_i64`.
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// Les sessions non effacées, dans l'ordre de la table : une lecture, sans
/// jointure ni index (garde-fou dans les tests). Sans condition sur le jeu
/// d'origine, que l'index `session_origin_game` pourrait servir en
/// cherchant chaque ligne dans la table.
pub(crate) const SESSIONS_PLAYED: &str =
    "SELECT origin_game_id, active_ms, started_at, utc_offset_min
     FROM session WHERE purge_after IS NULL";

impl ReadStore {
    /// Tous les jeux suivis, dans une seule transaction de lecture, sans
    /// ordre : l'écran choisit le sien ([`LibraryOrder`]).
    pub fn library(&self) -> Result<Vec<LibraryGame>> {
        let snapshot = self.conn.unchecked_transaction()?;
        let mut games = self.library_games()?;
        let mut absorbed = self.absorbed_games(None)?;
        for game in &mut games {
            game.absorbed = absorbed.remove(&game.id).unwrap_or_default();
        }
        snapshot.commit()?;
        Ok(games)
    }

    /// La bibliothèque a un autre jeu que `game`. S'arrête au premier trouvé,
    /// sans lire de session.
    pub fn has_other_game(&self, game: GameId) -> Result<bool> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM game t
                                WHERE t.id <> ?1 AND t.merged_into IS NULL AND NOT {ERASING})",
                ERASING = awaits_erasure!("t")
            ),
            [game.0],
            |row| row.get(0),
        )?)
    }

    fn library_games(&self) -> Result<Vec<LibraryGame>> {
        let played = self.played()?;
        let mut statement = self.conn.prepare(&format!(
            "WITH before AS (
                 SELECT COALESCE(g.merged_into, g.id) AS game_id, SUM(p.total_ms) AS total_ms
                 FROM prior_time p JOIN game g ON g.id = p.game_id
                 WHERE g.purge_after IS NULL
                 GROUP BY 1)
             SELECT t.id, {GAME_NAME}, COALESCE(before.total_ms, 0)
             FROM game t
             LEFT JOIN game_metadata md ON md.game_id = t.id
             LEFT JOIN before ON before.game_id = t.id
             WHERE t.merged_into IS NULL AND NOT {ERASING}",
            ERASING = awaits_erasure!("t")
        ))?;
        let rows = statement.query_map([], |row| {
            let id = GameId(row.get(0)?);
            let played = played.get(&id).copied().unwrap_or_default();
            Ok(LibraryGame {
                id,
                name: row.get(1)?,
                active: millis(played.active_ms),
                before_tracking: millis(row.get(2)?),
                // Les numéros de colonne sont ceux de `SESSIONS_PLAYED`.
                last_session: played
                    .last
                    .map(|(at, offset)| {
                        Ok::<_, rusqlite::Error>(LastSession {
                            at: timestamp(at, 2)?,
                            wall: wall_time(at + offset * 60_000, 3)?,
                        })
                    })
                    .transpose()?,
                absorbed: Vec::new(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Ce que chaque jeu a joué, par jeu pour les stats : les sessions
    /// comptées de `COUNTED_FROM`, additionnées ici plutôt que par SQLite,
    /// dont les jointures et le tri par jeu rendaient la lecture 3 à 4 fois
    /// plus lente (docs/perf/bibliotheque.md).
    fn played(&self) -> Result<ById<Played>> {
        let mut by_origin: ById<Played> = ById::default();
        let mut statement = self.conn.prepare(SESSIONS_PLAYED)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            // Une session non reconnue n'a pas de jeu d'origine.
            let Some(origin) = row.get::<_, Option<i64>>(0)? else {
                continue;
            };
            by_origin
                .entry(GameId(origin))
                .or_default()
                .add(row.get(1)?, row.get(2)?, row.get(3)?);
        }
        // Le jeu pour les stats d'un jeu d'origine, comme dans
        // `COUNTED_FROM` : lui, ou celui où il a été fusionné ; aucun si l'un
        // des deux a une échéance d'effacement (`purge_after`).
        let mut statement = self.conn.prepare(
            "SELECT g.id, COALESCE(g.merged_into, g.id)
             FROM game g LEFT JOIN game m ON m.id = g.merged_into
             WHERE g.purge_after IS NULL AND m.purge_after IS NULL",
        )?;
        let mut rows = statement.query([])?;
        let mut played: ById<Played> = ById::default();
        while let Some(row) = rows.next()? {
            if let Some(origin) = by_origin.get(&GameId(row.get(0)?)) {
                played
                    .entry(GameId(row.get(1)?))
                    .or_default()
                    .merge(*origin);
            }
        }
        Ok(played)
    }

    /// Les jeux fusionnés, par jeu où ils l'ont été, dans l'ordre de leur
    /// création ; ceux du seul jeu `into` s'il est donné (la fiche).
    pub(crate) fn absorbed_games(
        &self,
        into: Option<GameId>,
    ) -> Result<HashMap<GameId, Vec<AbsorbedGame>>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.merged_into, t.id, {GAME_NAME}
             FROM game t
             LEFT JOIN game_metadata md ON md.game_id = t.id
             WHERE t.merged_into IS NOT NULL AND NOT {ERASING}
               AND (?1 IS NULL OR t.merged_into = ?1)
             ORDER BY t.id",
            ERASING = awaits_erasure!("t")
        ))?;
        let mut games: HashMap<GameId, Vec<AbsorbedGame>> = HashMap::new();
        let rows = statement.query_map([into.map(|id| id.0)], |row| {
            Ok((
                GameId(row.get(0)?),
                AbsorbedGame {
                    id: GameId(row.get(1)?),
                    name: row.get(2)?,
                },
            ))
        })?;
        for row in rows {
            let (target, game) = row?;
            games.entry(target).or_default().push(game);
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests;
