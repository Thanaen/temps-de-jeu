//! Agrégats que l'interface lit pour l'accueil (T043, FR-010) : temps actif
//! par jour, par jeu et par période.
//!
//! Le temps est celui de `session.active_ms`, rangé à la date locale où la
//! session a commencé (FR-054) : une session à cheval sur minuit compte en
//! entier ce jour-là. Le jeu d'une session est le jeu où son jeu d'origine a
//! été fusionné, s'il l'a été. Les dates se comparent comme du texte
//! (`AAAA-MM-JJ`), bornes comprises.

use rusqlite::params;
use tdj_core::model::GameId;

use crate::{ReadStore, Result, live::GAME_NAME_SQL};

/// Ce que les stats comptent : ni la session, ni son jeu, ni le jeu où il a
/// été fusionné ne sont en cours d'effacement. Une session non reconnue n'a
/// pas de jeu d'origine : elle n'y est pas. Suppose les alias `s` (session),
/// `g` (son jeu d'origine) et `m` (le jeu cible de sa fusion, absent si
/// `g.merged_into` est vide).
pub(crate) const COUNTED_SQL: &str =
    "s.purge_after IS NULL AND g.purge_after IS NULL AND m.purge_after IS NULL";

/// Temps actif d'un jour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTotal {
    /// `AAAA-MM-JJ`.
    pub date: String,
    pub active_ms: i64,
}

/// Temps actif d'un jeu sur une période.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameTotal {
    /// Le jeu pour les stats (la cible d'une fusion, s'il y en a une).
    pub id: GameId,
    pub name: String,
    pub active_ms: i64,
}

impl ReadStore {
    /// Temps actif de chaque jour de `first` à `last` où il y en a eu, du
    /// plus ancien au plus récent. Un jour sans session n'a pas de ligne.
    pub fn daily_totals(&self, first: &str, last: &str) -> Result<Vec<DayTotal>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT s.local_date, SUM(s.active_ms)
             FROM session s
             JOIN game g ON g.id = s.origin_game_id
             LEFT JOIN game m ON m.id = g.merged_into
             WHERE s.local_date BETWEEN ?1 AND ?2 AND {COUNTED_SQL}
             GROUP BY s.local_date ORDER BY s.local_date"
        ))?;
        let rows = statement.query_map(params![first, last], |row| {
            Ok(DayTotal {
                date: row.get(0)?,
                active_ms: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Temps actif de chaque jeu joué de `first` à `last`, du plus joué au
    /// moins joué (à égalité, par nom). Un jeu sans temps actif n'y est pas.
    ///
    /// `started_by` borne les sessions à celles commencées au plus tard à cet
    /// instant, en heure murale locale (millisecondes depuis l'époque, comme
    /// si le décalage local était UTC) : c'est ce qui compare une période à
    /// la précédente « à ce stade ».
    pub fn game_totals(
        &self,
        first: &str,
        last: &str,
        started_by: Option<i64>,
    ) -> Result<Vec<GameTotal>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT t.id, {GAME_NAME_SQL}, SUM(s.active_ms)
             FROM session s
             JOIN game g ON g.id = s.origin_game_id
             LEFT JOIN game m ON m.id = g.merged_into
             JOIN game t ON t.id = COALESCE(g.merged_into, g.id)
             LEFT JOIN game_metadata md ON md.game_id = t.id
             WHERE s.local_date BETWEEN ?1 AND ?2 AND {COUNTED_SQL}
               AND s.started_at + s.utc_offset_min * 60000 <= ?3
             GROUP BY t.id
             HAVING SUM(s.active_ms) > 0
             ORDER BY 3 DESC, 2, t.id"
        ))?;
        let rows = statement.query_map(
            params![first, last, started_by.unwrap_or(i64::MAX)],
            |row| {
                Ok(GameTotal {
                    id: GameId(row.get(0)?),
                    name: row.get(1)?,
                    active_ms: row.get(2)?,
                })
            },
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Date locale de la première session comptée : le début du suivi, tel que
    /// la base le sait. `None` tant qu'aucune session n'a été mesurée.
    pub fn first_session_date(&self) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            &format!(
                "SELECT MIN(s.local_date)
                 FROM session s
                 JOIN game g ON g.id = s.origin_game_id
                 LEFT JOIN game m ON m.id = g.merged_into
                 WHERE {COUNTED_SQL}"
            ),
            [],
            |row| row.get(0),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use tdj_core::identity::Title;
    use tdj_core::model::{Detection, Launcher, Precision, ProgramId, SourceKind};

    use super::*;
    use crate::{NewSession, Store};

    const STEAM: SourceKind = SourceKind::Launcher(Launcher::Steam);
    const HOUR: i64 = 3_600_000;
    /// Le samedi 5 décembre 2026 à minuit, en UTC.
    const SATURDAY: i64 = 1_796_428_800_000;

    /// Un historique connu : trois jeux (dont un fusionné dans un autre), un
    /// programme non reconnu, une session supprimée, sur deux semaines.
    struct History {
        _dir: tempfile::TempDir,
        store: Store,
        read: ReadStore,
        asterie: GameId,
        orbite: GameId,
        prototype: GameId,
    }

    fn history() -> History {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let mut store = Store::open(&path).unwrap();
        let mut game = |name: &str, id: &str| {
            store
                .game_for_title(
                    &Title {
                        name: name.into(),
                        source: STEAM,
                        external_id: id.into(),
                    },
                    0,
                )
                .unwrap()
        };
        let asterie = game("Astérie", "1");
        let orbite = game("Orbite basse", "2");
        let prototype = game("Prototype Lumen", "3");
        let history = History {
            read: ReadStore::open(&path).unwrap(),
            _dir: dir,
            store,
            asterie,
            orbite,
            prototype,
        };
        // Semaine du 30 novembre (lundi) : Astérie 1 h le lundi et 2 h le
        // vendredi, Orbite basse 1 h le vendredi, le prototype 30 min le jeudi.
        history.play(asterie, "2026-11-30", -5 * 24 * HOUR + 21 * HOUR, 0, HOUR);
        history.play(asterie, "2026-12-04", -24 * HOUR + 20 * HOUR, 0, 2 * HOUR);
        history.play(orbite, "2026-12-04", -24 * HOUR + 18 * HOUR, 0, HOUR);
        history.play(
            prototype,
            "2026-12-03",
            -2 * 24 * HOUR + 10 * HOUR,
            0,
            HOUR / 2,
        );
        // Semaine d'avant : Astérie 3 h le mardi 24, 1 h le samedi 28.
        history.play(
            asterie,
            "2026-11-24",
            -11 * 24 * HOUR + 22 * HOUR,
            0,
            3 * HOUR,
        );
        history.play(asterie, "2026-11-28", -7 * 24 * HOUR + 9 * HOUR, 0, HOUR);
        history
    }

    impl History {
        /// Une session de `active_ms` qui a commencé `SATURDAY + offset_ms`.
        fn play(
            &self,
            game: GameId,
            date: &str,
            offset_ms: i64,
            utc_offset_min: i32,
            active_ms: i64,
        ) {
            let program = self
                .store
                .find_or_create_program(&format!("exe-{}", game.0), "exe", Some(game))
                .unwrap()
                .id;
            self.session(
                program,
                date,
                SATURDAY + offset_ms,
                utc_offset_min,
                active_ms,
            );
        }

        fn session(
            &self,
            program: ProgramId,
            date: &str,
            at: i64,
            utc_offset_min: i32,
            active_ms: i64,
        ) {
            let id = self
                .store
                .open_session(&NewSession {
                    program_id: program,
                    started_at_ms: at,
                    local_date: date,
                    utc_offset_min,
                    detection: Detection::Catalog,
                    precision: Precision::Full,
                })
                .unwrap();
            self.store
                .connection()
                .execute(
                    "UPDATE session SET active_ms = ?2, launched_ms = ?2, is_open = 0 WHERE id = ?1",
                    params![id.0, active_ms],
                )
                .unwrap();
        }

        fn sql(&self, sql: &str, args: impl rusqlite::Params) {
            self.store.connection().execute(sql, args).unwrap();
        }
    }

    fn days(history: &History) -> Vec<(String, i64)> {
        history
            .read
            .daily_totals("2026-11-30", "2026-12-06")
            .unwrap()
            .into_iter()
            .map(|d| (d.date, d.active_ms / HOUR * 2))
            .collect()
    }

    #[test]
    fn days_sum_the_active_time_of_their_sessions() {
        let history = history();
        // Demi-heures : 1 h, 1 h le jeudi (30 min), 3 h le vendredi.
        assert_eq!(
            days(&history),
            [
                ("2026-11-30".to_owned(), 2),
                ("2026-12-03".to_owned(), 0),
                ("2026-12-04".to_owned(), 6),
            ]
        );
        let thursday = history
            .read
            .daily_totals("2026-12-03", "2026-12-03")
            .unwrap();
        assert_eq!(thursday[0].active_ms, HOUR / 2);
        assert!(
            history
                .read
                .daily_totals("2026-12-05", "2026-12-06")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn games_are_ranked_by_time_then_name() {
        let history = history();
        let week = history
            .read
            .game_totals("2026-11-30", "2026-12-06", None)
            .unwrap();
        let names: Vec<_> = week
            .iter()
            .map(|g| (g.name.as_str(), g.active_ms / (HOUR / 2)))
            .collect();
        assert_eq!(
            names,
            [("Astérie", 6), ("Orbite basse", 2), ("Prototype Lumen", 1)]
        );
        assert_eq!(week[0].id, history.asterie);
        // La somme de la liste est le total des jours (DESIGN.md, règle 16).
        let by_game: i64 = week.iter().map(|g| g.active_ms).sum();
        let by_day: i64 = history
            .read
            .daily_totals("2026-11-30", "2026-12-06")
            .unwrap()
            .iter()
            .map(|d| d.active_ms)
            .sum();
        assert_eq!(by_game, by_day);
        // Deux jeux à égalité se rangent par nom.
        history.play(history.orbite, "2026-12-01", -4 * 24 * HOUR, 0, HOUR);
        history.play(history.asterie, "2026-12-02", -3 * 24 * HOUR, 0, 0);
        let names: Vec<_> = history
            .read
            .game_totals("2026-11-30", "2026-12-06", None)
            .unwrap()
            .into_iter()
            .map(|g| g.name)
            .collect();
        assert_eq!(names, ["Astérie", "Orbite basse", "Prototype Lumen"]);
    }

    #[test]
    fn a_merged_game_counts_for_its_target() {
        let history = history();
        history.sql(
            "UPDATE game SET merged_into = ?2 WHERE id = ?1",
            [history.prototype.0, history.asterie.0],
        );
        let week = history
            .read
            .game_totals("2026-11-30", "2026-12-06", None)
            .unwrap();
        assert_eq!(week.len(), 2);
        assert_eq!(
            (week[0].id, week[0].active_ms),
            (history.asterie, 3 * HOUR + HOUR / 2)
        );
        // Séparé : il retrouve ses sessions (FR-025).
        history.sql(
            "UPDATE game SET merged_into = NULL WHERE id = ?1",
            [history.prototype.0],
        );
        assert_eq!(
            history
                .read
                .game_totals("2026-11-30", "2026-12-06", None)
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn what_is_being_erased_or_unrecognized_is_not_counted() {
        let history = history();
        let unknown = history
            .store
            .find_or_create_program("u", "u", None)
            .unwrap()
            .id;
        history.session(unknown, "2026-12-04", SATURDAY - HOUR, 0, 5 * HOUR);
        let total = |h: &History| h.read.daily_totals("2026-12-04", "2026-12-04").unwrap();
        assert_eq!(total(&history)[0].active_ms, 3 * HOUR);
        history.sql(
            "UPDATE game SET purge_after = 9 WHERE id = ?1",
            [history.orbite.0],
        );
        assert_eq!(total(&history)[0].active_ms, 2 * HOUR);
        history.sql(
            "UPDATE session SET purge_after = 9 WHERE local_date = '2026-12-04'",
            [],
        );
        assert!(total(&history).is_empty());
        // Un jeu fusionné dans un jeu en cours d'effacement n'est plus compté.
        history.sql(
            "UPDATE game SET merged_into = ?2 WHERE id = ?1",
            [history.prototype.0, history.orbite.0],
        );
        assert!(
            history
                .read
                .game_totals("2026-12-03", "2026-12-03", None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_session_over_midnight_belongs_to_the_day_it_started() {
        let history = history();
        // Commencée le 1er décembre à 23 h 30 (UTC+1), 2 h de jeu.
        history.play(
            history.orbite,
            "2026-12-01",
            -4 * 24 * HOUR + 22 * HOUR + HOUR / 2,
            60,
            2 * HOUR,
        );
        let tuesday = history
            .read
            .daily_totals("2026-12-01", "2026-12-01")
            .unwrap();
        assert_eq!(tuesday[0].active_ms, 2 * HOUR);
        assert!(
            history
                .read
                .daily_totals("2026-12-02", "2026-12-02")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_same_stage_of_the_previous_week_stops_at_the_same_day_and_hour() {
        let history = history();
        // « À ce stade » : vendredi 4 décembre à 20 h 30, donc, une semaine
        // plus tôt, le vendredi 27 novembre à 20 h 30. La semaine d'avant a
        // déjà le mardi 24 à 22 h (3 h) et le samedi 28 à 9 h (1 h).
        let friday_27 = SATURDAY - 8 * 24 * HOUR;
        history.play(
            history.asterie,
            "2026-11-27",
            friday_27 - SATURDAY + 19 * HOUR,
            0,
            HOUR,
        );
        history.play(
            history.asterie,
            "2026-11-27",
            friday_27 - SATURDAY + 22 * HOUR,
            0,
            4 * HOUR,
        );
        let stage = |until: Option<i64>| -> i64 {
            let games = history
                .read
                .game_totals("2026-11-23", "2026-11-29", until)
                .unwrap();
            games.iter().map(|g| g.active_ms).sum()
        };
        let cutoff = friday_27 + 20 * HOUR + HOUR / 2;
        assert_eq!(stage(Some(cutoff)), 4 * HOUR);
        assert_eq!(stage(None), 9 * HOUR);
        // Le décalage local compte : la même session, vue en UTC+2, a
        // commencé deux heures plus tard sur l'horloge murale.
        history.sql(
            "UPDATE session SET utc_offset_min = 120 WHERE local_date = '2026-11-24'",
            [],
        );
        assert_eq!(stage(Some(cutoff)), 4 * HOUR);
        history.sql(
            "UPDATE session SET utc_offset_min = 120 WHERE local_date = '2026-11-27'",
            [],
        );
        // 19 h devient 21 h : après 20 h 30, la session du soir sort du compte.
        assert_eq!(stage(Some(cutoff)), 3 * HOUR);
    }

    #[test]
    fn tracking_starts_at_the_first_counted_session() {
        let history = history();
        assert_eq!(
            history.read.first_session_date().unwrap().as_deref(),
            Some("2026-11-24")
        );
        history.sql(
            "UPDATE session SET purge_after = 9 WHERE local_date = '2026-11-24'",
            [],
        );
        assert_eq!(
            history.read.first_session_date().unwrap().as_deref(),
            Some("2026-11-28")
        );
        history.sql("UPDATE session SET purge_after = 9", []);
        assert_eq!(history.read.first_session_date().unwrap(), None);
    }
}
