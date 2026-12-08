//! Ce que la boucle de l'agent lit et écrit en plus des sessions (T036) :
//! rattachement d'un titre à un jeu, état de l'app, totaux du jour.

use rusqlite::{OptionalExtension, params};
use tdj_core::identity::{KnownGame, Title, find_game};
use tdj_core::model::{GameId, SourceKind};

use crate::{Result, Store};

impl Store {
    /// Le jeu d'un titre reconnu (FR-003). L'identifiant de la source
    /// d'abord ; sinon un jeu déjà connu de même nom (Steam puis catalogue
    /// embarqué), auquel on ajoute ce lien ; sinon un nouveau jeu.
    ///
    /// Les jeux en cours d'effacement et ceux fusionnés dans un autre ne
    /// reçoivent pas de nouveau titre par leur nom.
    pub fn game_for_title(&mut self, title: &Title, now_ms: i64) -> Result<GameId> {
        let tx = self.conn.transaction()?;
        let exact: Option<i64> = tx
            .query_row(
                "SELECT game_id FROM game_source WHERE launcher = ?1 AND external_id = ?2",
                params![title.source.as_str(), title.external_id],
                |row| row.get(0),
            )
            .optional()?;
        let id = if let Some(id) = exact {
            GameId(id)
        } else {
            let known = known_games(&tx)?;
            let by_name = find_game(title, &known);
            let id = match by_name {
                Some(id) => id,
                None => {
                    tx.execute(
                        "INSERT INTO game (detected_name, created_at) VALUES (?1, ?2)",
                        params![title.name, now_ms],
                    )?;
                    GameId(tx.last_insert_rowid())
                }
            };
            tx.execute(
                "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, ?2, ?3)",
                params![id.0, title.source.as_str(), title.external_id],
            )?;
            id
        };
        tx.commit()?;
        Ok(id)
    }

    pub fn app_state(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_app_state(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO app_state (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Temps actif écrit des sessions d'une date locale, tel que les stats le
    /// comptent : ni la session, ni son jeu, ni le jeu où il a été fusionné
    /// ne sont en cours d'effacement. Une session non reconnue n'a pas de jeu
    /// d'origine : elle n'y est pas.
    pub fn today_active_ms(&self, local_date: &str) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(s.active_ms), 0)
             FROM session s
             JOIN game g ON g.id = s.origin_game_id
             LEFT JOIN game m ON m.id = g.merged_into
             WHERE s.local_date = ?1 AND s.purge_after IS NULL
               AND g.purge_after IS NULL AND m.purge_after IS NULL",
            [local_date],
            |row| row.get(0),
        )?)
    }

    /// Programmes non reconnus qui attendent la décision de l'utilisateur.
    pub fn unrecognized_pending(&self) -> Result<u32> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM program WHERE state = 'unrecognized' AND purge_after IS NULL",
            [],
            |row| row.get(0),
        )?)
    }

    /// Jeu pour les stats (la cible d'une fusion, s'il y en a une) et nom
    /// affiché : celui de l'utilisateur, sinon le nom officiel, sinon le nom
    /// détecté. `None` si le jeu n'existe plus.
    pub fn game_name(&self, game: GameId) -> Result<Option<(GameId, String)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT t.id,
                        COALESCE(NULLIF(t.custom_name, ''), NULLIF(md.official_name, ''), t.detected_name)
                 FROM game g
                 JOIN game t ON t.id = COALESCE(g.merged_into, g.id)
                 LEFT JOIN game_metadata md ON md.game_id = t.id
                 WHERE g.id = ?1",
                [game.0],
                |row| Ok((GameId(row.get(0)?), row.get(1)?)),
            )
            .optional()?)
    }
}

/// Les jeux auxquels un titre peut se rattacher par son nom : ni effacés, ni
/// fusionnés.
fn known_games(tx: &rusqlite::Transaction<'_>) -> Result<Vec<KnownGame>> {
    let mut games = tx
        .prepare(
            "SELECT id, detected_name FROM game
             WHERE purge_after IS NULL AND merged_into IS NULL ORDER BY id",
        )?
        .query_map([], |row| {
            Ok(KnownGame {
                id: GameId(row.get(0)?),
                name: row.get(1)?,
                sources: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut sources =
        tx.prepare("SELECT launcher, external_id FROM game_source WHERE game_id = ?1")?;
    for game in &mut games {
        game.sources = sources
            .query_map([game.id.0], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            // Le CHECK de la table garantit l'une des formes connues.
            .filter_map(|(launcher, id)| SourceKind::parse(&launcher).map(|kind| (kind, id)))
            .collect();
    }
    Ok(games)
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use tdj_core::model::{Detection, Launcher, Precision, ProgramId};

    use super::*;
    use crate::NewSession;

    const STEAM: SourceKind = SourceKind::Launcher(Launcher::Steam);

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).unwrap();
        (dir, store)
    }

    fn title(name: &str, source: SourceKind, id: &str) -> Title {
        Title {
            name: name.into(),
            source,
            external_id: id.into(),
        }
    }

    fn session(store: &Store, program: ProgramId, date: &str, active_ms: i64) {
        let id = store
            .open_session(&NewSession {
                program_id: program,
                started_at_ms: 0,
                local_date: date,
                utc_offset_min: 0,
                detection: Detection::Catalog,
                precision: Precision::Full,
            })
            .unwrap();
        store
            .connection()
            .execute(
                "UPDATE session SET active_ms = ?2, launched_ms = ?2 WHERE id = ?1",
                params![id.0, active_ms],
            )
            .unwrap();
    }

    #[test]
    fn a_title_seen_by_two_sources_is_one_game() {
        let (_dir, mut store) = store();
        let steam = store
            .game_for_title(&title("ELDEN RING™", STEAM, "1245620"), 1)
            .unwrap();
        // Même source et même identifiant : le même jeu, quel que soit le nom.
        assert_eq!(
            store
                .game_for_title(&title("Autre nom", STEAM, "1245620"), 2)
                .unwrap(),
            steam
        );
        // Une autre source, même nom : rattaché, et le lien est écrit.
        let catalog = title("Elden Ring", SourceKind::Catalog, "elden-ring");
        assert_eq!(store.game_for_title(&catalog, 3).unwrap(), steam);
        let links: i64 = store
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM game_source WHERE game_id = ?1",
                [steam.0],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(links, 2);
        // Le lien tient : l'identifiant suffit désormais.
        let renamed = title("Renommé", SourceKind::Catalog, "elden-ring");
        assert_eq!(store.game_for_title(&renamed, 4).unwrap(), steam);
        // Un autre titre est un autre jeu.
        let other = store
            .game_for_title(&title("Hades", STEAM, "1145360"), 5)
            .unwrap();
        assert_ne!(other, steam);
    }

    #[test]
    fn a_game_being_deleted_or_merged_is_not_joined_by_name() {
        let (_dir, mut store) = store();
        let gone = store
            .game_for_title(&title("Hades", STEAM, "1"), 1)
            .unwrap();
        store
            .connection()
            .execute("UPDATE game SET purge_after = 9 WHERE id = ?1", [gone.0])
            .unwrap();
        let again = store
            .game_for_title(&title("Hades", SourceKind::Catalog, "hades"), 2)
            .unwrap();
        assert_ne!(again, gone);
    }

    #[test]
    fn app_state_keeps_the_last_value() {
        let (_dir, store) = store();
        assert_eq!(store.app_state("k").unwrap(), None);
        store.set_app_state("k", "1").unwrap();
        store.set_app_state("k", "2").unwrap();
        assert_eq!(store.app_state("k").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn today_counts_what_the_stats_count() {
        let (_dir, mut store) = store();
        let hades = store
            .game_for_title(&title("Hades", STEAM, "1"), 0)
            .unwrap();
        let other = store
            .game_for_title(&title("Celeste", STEAM, "2"), 0)
            .unwrap();
        let gone = store.game_for_title(&title("Gone", STEAM, "3"), 0).unwrap();
        let prog = |identity: &str, game: Option<GameId>| {
            store
                .find_or_create_program(identity, identity, game)
                .unwrap()
                .id
        };
        let (a, b, c, unknown) = (
            prog("a", Some(hades)),
            prog("b", Some(other)),
            prog("c", Some(gone)),
            prog("u", None),
        );
        session(&store, a, "2026-12-07", 1_000);
        session(&store, a, "2026-12-06", 50_000);
        session(&store, b, "2026-12-07", 200);
        session(&store, c, "2026-12-07", 7_000);
        session(&store, unknown, "2026-12-07", 9_000);
        let deleted = {
            session(&store, a, "2026-12-07", 40);
            store.connection().last_insert_rowid()
        };
        store
            .connection()
            .execute(
                "UPDATE session SET purge_after = 9 WHERE id = ?1",
                [deleted],
            )
            .unwrap();
        store
            .connection()
            .execute("UPDATE game SET purge_after = 9 WHERE id = ?1", [gone.0])
            .unwrap();
        assert_eq!(store.today_active_ms("2026-12-07").unwrap(), 1_200);
        assert_eq!(store.today_active_ms("2026-12-01").unwrap(), 0);

        // Fusionné dans un jeu en cours d'effacement : plus compté.
        store
            .connection()
            .execute(
                "UPDATE game SET merged_into = ?2 WHERE id = ?1",
                [other.0, gone.0],
            )
            .unwrap();
        assert_eq!(store.today_active_ms("2026-12-07").unwrap(), 1_000);
    }

    #[test]
    fn unrecognized_programs_are_counted_until_decided() {
        let (_dir, store) = store();
        assert_eq!(store.unrecognized_pending().unwrap(), 0);
        store.find_or_create_program("/a", "a", None).unwrap();
        store.find_or_create_program("/b", "b", None).unwrap();
        store.find_or_create_program("/c", "c", None).unwrap();
        store
            .connection()
            .execute(
                "UPDATE program SET purge_after = 9 WHERE identity = '/b'",
                [],
            )
            .unwrap();
        store
            .connection()
            .execute(
                "UPDATE program SET state = 'dismissed' WHERE identity = '/c'",
                [],
            )
            .unwrap();
        assert_eq!(store.unrecognized_pending().unwrap(), 1);
    }

    #[test]
    fn game_name_prefers_the_user_then_the_official_name() {
        let (_dir, mut store) = store();
        let hades = store
            .game_for_title(&title("hades.exe", STEAM, "1"), 0)
            .unwrap();
        let target = store
            .game_for_title(&title("Celeste", STEAM, "2"), 0)
            .unwrap();
        let name = |store: &Store, id| store.game_name(id).unwrap();
        assert_eq!(name(&store, hades), Some((hades, "hades.exe".into())));

        store
            .connection()
            .execute(
                "INSERT INTO game_metadata (game_id, official_name, status, last_attempt_at)
                 VALUES (?1, 'Hades', 'fetched', 0)",
                [hades.0],
            )
            .unwrap();
        assert_eq!(name(&store, hades), Some((hades, "Hades".into())));

        store
            .connection()
            .execute(
                "UPDATE game SET custom_name = 'Mon Hades' WHERE id = ?1",
                [hades.0],
            )
            .unwrap();
        assert_eq!(name(&store, hades), Some((hades, "Mon Hades".into())));

        // Fusionné : le nom et l'identifiant sont ceux de la cible.
        store
            .connection()
            .execute(
                "UPDATE game SET merged_into = ?2 WHERE id = ?1",
                [hades.0, target.0],
            )
            .unwrap();
        assert_eq!(name(&store, hades), Some((target, "Celeste".into())));
        assert_eq!(name(&store, GameId(999)), None);
    }
}
