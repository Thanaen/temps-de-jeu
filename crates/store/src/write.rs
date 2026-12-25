//! Écritures de l'agent (T010) : jeux, programmes et sessions.

use std::collections::BTreeMap;

use rusqlite::{OptionalExtension, Transaction, named_params, params};
use tdj_core::identity::{KnownGame, Title, find_game};
use tdj_core::launcher::PriorPlaytime;
use tdj_core::model::{
    Detection, GameId, Launcher, Precision, ProgramId, ProgramState, SessionId, SourceKind,
};

use crate::{Error, Result, Store, set_app_state};

/// Clé de `app_state` posée par l'import du temps des launchers (FR-032) :
/// il n'a lieu qu'une fois, et pas après « Tout effacer ».
const PRIOR_TIME_IMPORTED: &str = "prior_time_imported_at";
/// Les launchers dont le temps n'a pas pu être lu à l'import, séparés par
/// des virgules : relus au démarrage suivant. Jamais posée avec la marque.
const PRIOR_TIME_PENDING: &str = "prior_time_pending";

/// Ferme un import du temps des launchers resté en attente : « Tout
/// effacer » ne laisse pas revenir le temps d'un launcher lu plus tard.
pub(crate) fn close_prior_time(tx: &Transaction) -> Result<()> {
    tx.execute(
        "UPDATE app_state SET key = ?1, value = CAST(unixepoch('subsec') * 1000 AS INTEGER)
         WHERE key = ?2",
        [PRIOR_TIME_IMPORTED, PRIOR_TIME_PENDING],
    )?;
    Ok(())
}

fn encode_launchers(launchers: &[Launcher]) -> String {
    let names: Vec<&str> = launchers.iter().map(|launcher| launcher.as_str()).collect();
    names.join(",")
}

/// Un nom inconnu (écrit par une version plus récente) est ignoré : cette
/// version ne saurait pas lire ce launcher.
fn decode_launchers(list: &str) -> Vec<Launcher> {
    list.split(',').filter_map(Launcher::parse).collect()
}

/// Un programme tel que la base le connaît.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub id: ProgramId,
    pub state: ProgramState,
    pub game_id: Option<GameId>,
    /// L'état vient d'une correction : la détection ne le contredit jamais
    /// (principe II).
    pub decided_by_user: bool,
}

/// Début d'une session. Son jeu d'origine est celui du programme à cet
/// instant (data-model.md) : la base le lit elle-même.
#[derive(Debug, Clone)]
pub struct NewSession<'a> {
    pub program_id: ProgramId,
    pub started_at_ms: i64,
    /// Date locale du début, `AAAA-MM-JJ` (FR-054).
    pub local_date: &'a str,
    pub utc_offset_min: i32,
    pub detection: Detection,
    pub precision: Precision,
}

/// Mesures d'une session en cours, à son point de contrôle ou à sa clôture.
#[derive(Debug, Clone, Copy)]
pub struct SessionProgress {
    pub ended_at_ms: i64,
    pub active_ms: i64,
    pub launched_ms: i64,
    pub precision: Precision,
}

impl Store {
    /// Retrouve un programme par son identité, ou l'enregistre : comme jeu
    /// de `game` s'il est donné, sinon comme non reconnu (FR-008).
    ///
    /// Un programme déjà connu est rendu tel quel : la détection ne change
    /// jamais un état existant, en particulier une correction ou un
    /// programme écarté.
    pub fn find_or_create_program(
        &self,
        identity: &str,
        display_name: &str,
        game: Option<GameId>,
    ) -> Result<Program> {
        if let Some(program) = self.program(identity)? {
            return Ok(program);
        }
        let state = if game.is_some() {
            ProgramState::Game
        } else {
            ProgramState::Unrecognized
        };
        self.conn.execute(
            "INSERT INTO program (identity, display_name, state, game_id) VALUES (?1, ?2, ?3, ?4)",
            params![identity, display_name, state.as_str(), game.map(|g| g.0)],
        )?;
        Ok(Program {
            id: ProgramId(self.conn.last_insert_rowid()),
            state,
            game_id: game,
            decided_by_user: false,
        })
    }

    /// Le jeu d'un titre reconnu (FR-003). L'identifiant de la source
    /// d'abord ; sinon un jeu déjà connu de même nom (Steam puis catalogue
    /// embarqué), auquel on ajoute ce lien ; sinon un nouveau jeu.
    ///
    /// Les jeux en cours d'effacement et ceux fusionnés dans un autre ne
    /// reçoivent pas de nouveau titre par leur nom.
    pub fn game_for_title(&mut self, title: &Title, now_ms: i64) -> Result<GameId> {
        let tx = self.conn.transaction()?;
        let id = game_for_title(&tx, title, now_ms)?;
        tx.commit()?;
        Ok(id)
    }

    /// L'import du temps des launchers (FR-032) a-t-il déjà eu lieu pour
    /// tous les launchers ?
    pub fn prior_time_imported(&self) -> Result<bool> {
        Ok(self.app_state(PRIOR_TIME_IMPORTED)?.is_some())
    }

    /// Les launchers dont le temps reste à importer (FR-032) : tous avant le
    /// premier import, ceux qui y étaient illisibles ensuite ; `None` une
    /// fois l'import fait.
    pub fn prior_time_to_read(&self) -> Result<Option<Vec<Launcher>>> {
        if self.prior_time_imported()? {
            return Ok(None);
        }
        Ok(Some(match self.app_state(PRIOR_TIME_PENDING)? {
            None => Launcher::ALL.to_vec(),
            Some(list) => decode_launchers(&list),
        }))
    }

    /// Temps antérieur des launchers (FR-032), avec le nom du jeu chez son
    /// launcher : chaque titre rejoint son jeu, ou en crée un, et son temps
    /// s'écrit à part des sessions, en une transaction qui pose aussi la
    /// marque. `pending` liste les launchers qui n'ont pas pu être lus :
    /// l'import reste ouvert pour eux seuls. Déjà fait, il ne fait rien. Le
    /// total d'un launcher compte aussi les heures que Temps de Jeu a déjà
    /// mesurées pour ce jeu par ce launcher (installation d'avant l'import,
    /// ou depuis qu'il est en attente) : elles en sont retirées, pour ne pas
    /// les compter deux fois. Quand ce launcher est le seul du jeu, il a
    /// aussi compté les sessions d'un programme qu'il ne déclarait pas : vu
    /// avant que le jeu soit reconnu, reconnu par le catalogue embarqué, ou
    /// tranché par l'utilisateur. Elles en sont retirées.
    pub fn import_prior_time(
        &mut self,
        times: &[(String, PriorPlaytime)],
        pending: &[Launcher],
        now_ms: i64,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        let done: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM app_state WHERE key = ?1)",
            [PRIOR_TIME_IMPORTED],
            |row| row.get(0),
        )?;
        if done {
            return Ok(());
        }
        let mut known = KnownGames::default();
        let mut totals: BTreeMap<(i64, Launcher), i64> = BTreeMap::new();
        for (name, time) in times {
            let game = known.game_for_title(
                &tx,
                &Title {
                    name: name.clone(),
                    source: SourceKind::Launcher(time.launcher),
                    external_id: time.external_id.clone(),
                },
                now_ms,
            )?;
            let ms = i64::try_from(time.total.as_millis()).unwrap_or(i64::MAX);
            let total = totals.entry((game.0, time.launcher)).or_default();
            *total = total.saturating_add(ms);
        }
        for ((game, launcher), total_ms) in totals {
            let only_launcher = launchers_of(&tx, game)?.iter().all(|&l| l == launcher);
            let measured: i64 = tx.query_row(
                "SELECT COALESCE(SUM(launched_ms), 0) FROM session
                 WHERE origin_game_id = :game
                   AND (detection = :launcher
                        OR (:only_launcher AND detection IN (:heuristic, :catalog, :user)))",
                named_params! {
                    ":game": game,
                    ":launcher": Detection::Launcher(launcher).to_text(),
                    ":only_launcher": only_launcher,
                    ":heuristic": Detection::Heuristic.to_text(),
                    ":catalog": Detection::Catalog.to_text(),
                    ":user": Detection::User.to_text(),
                },
                |row| row.get(0),
            )?;
            let total_ms = total_ms.saturating_sub(measured);
            if total_ms > 0 {
                tx.execute(
                    "INSERT INTO prior_time (game_id, launcher, total_ms, imported_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![game, launcher.as_str(), total_ms, now_ms],
                )?;
            }
        }
        if pending.is_empty() {
            set_app_state(&tx, PRIOR_TIME_IMPORTED, &now_ms.to_string())?;
            tx.execute("DELETE FROM app_state WHERE key = ?1", [PRIOR_TIME_PENDING])?;
        } else {
            set_app_state(&tx, PRIOR_TIME_PENDING, &encode_launchers(pending))?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Un programme non reconnu que le catalogue ou un launcher reconnaît
    /// désormais devient un jeu, et ses sessions déjà écrites prennent ce jeu
    /// pour origine (data-model.md). Une décision de l'utilisateur n'est
    /// jamais touchée (principe II), pas plus qu'un programme écarté. Rend
    /// vrai si le programme a été promu.
    pub fn promote_to_game(&mut self, program: ProgramId, game: GameId) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let promoted = tx.execute(
            "UPDATE program SET state = 'game', game_id = ?2
             WHERE id = ?1 AND state = 'unrecognized' AND decided_by_user = 0",
            params![program.0, game.0],
        )?;
        if promoted > 0 {
            tx.execute(
                "UPDATE session SET origin_game_id = ?2
                 WHERE program_id = ?1 AND origin_game_id IS NULL",
                params![program.0, game.0],
            )?;
        }
        tx.commit()?;
        Ok(promoted > 0)
    }

    /// Oublie les programmes non reconnus que personne n'a tranchés et que
    /// `excluded` écarte d'office : ce que les listes embarquées d'une
    /// version plus récente excluent (l'écran de verrouillage de Windows,
    /// #109). Le programme et ses sessions sont supprimés, comme s'il avait
    /// été exclu dès le départ (FR-042). `excluded` reçoit l'identité du
    /// programme, son chemin (`steam:<id>` pour un jeu Steam, que la règle 5
    /// n'exclut jamais). Rend le nombre de programmes oubliés.
    pub fn forget_excluded(&mut self, excluded: impl Fn(&str) -> bool) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let candidates: Vec<(i64, String)> = tx
            .prepare(
                "SELECT id, identity FROM program
                 WHERE state = 'unrecognized' AND decided_by_user = 0",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let forgotten: Vec<i64> = candidates
            .into_iter()
            .filter(|(_, identity)| excluded(identity))
            .map(|(id, _)| id)
            .collect();
        for id in &forgotten {
            tx.execute("DELETE FROM session WHERE program_id = ?1", [id])?;
            tx.execute("DELETE FROM program WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(forgotten.len())
    }

    /// Le programme enregistré sous cette identité, s'il y en a un.
    pub fn program(&self, identity: &str) -> Result<Option<Program>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, state, game_id, decided_by_user FROM program WHERE identity = ?1",
                [identity],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, bool>(3)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(|(id, state, game_id, decided_by_user)| Program {
            id: ProgramId(id),
            // Le CHECK de la table garantit l'une des trois valeurs.
            state: ProgramState::parse(&state).expect("program.state contraint par le schéma"),
            game_id: game_id.map(GameId),
            decided_by_user,
        }))
    }

    /// Ouvre une session à l'instant de lancement, sans durée encore.
    pub fn open_session(&self, session: &NewSession<'_>) -> Result<SessionId> {
        let inserted = self.conn.execute(
            "INSERT INTO session (program_id, origin_game_id, started_at, ended_at, local_date,
                                  utc_offset_min, active_ms, launched_ms, detection, precision, is_open)
             SELECT id, CASE WHEN state = 'game' THEN game_id END, ?2, ?2, ?3, ?4, 0, 0, ?5, ?6, 1
             FROM program WHERE id = ?1",
            params![
                session.program_id.0,
                session.started_at_ms,
                session.local_date,
                session.utc_offset_min,
                session.detection.to_text(),
                session.precision.as_str(),
            ],
        )?;
        if inserted == 0 {
            return Err(Error::UnknownProgram(session.program_id));
        }
        Ok(SessionId(self.conn.last_insert_rowid()))
    }

    /// Point de contrôle d'une session ouverte (toutes les 60 s, R3) : un
    /// arrêt brutal ne perd que ce qui suit le dernier point.
    pub fn checkpoint_session(&self, id: SessionId, progress: &SessionProgress) -> Result<()> {
        self.update_open_session(
            // is_open hors du SET : la citer, même à valeur égale, réécrit
            // l'index partiel session_open et ajoute une trame au journal à
            // chaque point (docs/perf/ecritures-du-suivi.md). MAX : une
            // horloge murale qui recule ne place pas la fin avant le début.
            "UPDATE session SET ended_at = MAX(?2, started_at), active_ms = ?3, launched_ms = ?4,
                                precision = ?5
             WHERE id = ?1 AND is_open = 1",
            id,
            progress,
        )
    }

    /// Clôt une session ouverte à la fermeture du programme.
    pub fn close_session(&self, id: SessionId, progress: &SessionProgress) -> Result<()> {
        self.update_open_session(
            "UPDATE session SET ended_at = MAX(?2, started_at), active_ms = ?3, launched_ms = ?4,
                                precision = ?5, is_open = 0
             WHERE id = ?1 AND is_open = 1",
            id,
            progress,
        )
    }

    /// `sql` prend l'identifiant en ?1, puis la fin, les deux durées et la
    /// précision, et ne touche que la session si elle est encore ouverte
    /// (`AND is_open = 1`) : sinon, `SessionNotOpen`.
    fn update_open_session(
        &self,
        sql: &str,
        id: SessionId,
        progress: &SessionProgress,
    ) -> Result<()> {
        let updated = self.conn.execute(
            sql,
            params![
                id.0,
                progress.ended_at_ms,
                progress.active_ms,
                progress.launched_ms,
                progress.precision.as_str(),
            ],
        )?;
        if updated == 0 {
            return Err(Error::SessionNotOpen(id));
        }
        Ok(())
    }

    /// Clôt à leur dernier point de contrôle les sessions restées ouvertes
    /// après un arrêt brutal (FR-007). Rend leur nombre.
    pub fn close_open_sessions(&self) -> Result<usize> {
        Ok(self
            .conn
            .execute("UPDATE session SET is_open = 0 WHERE is_open = 1", [])?)
    }
}

/// Les jeux auxquels un titre peut se rattacher par son nom : ni effacés, ni
/// fusionnés, avec leurs sources.
fn known_games(tx: &rusqlite::Connection) -> Result<Vec<KnownGame>> {
    let mut games: BTreeMap<i64, KnownGame> = BTreeMap::new();
    let mut rows = tx.prepare(
        "SELECT g.id, g.detected_name, s.launcher, s.external_id
         FROM game g LEFT JOIN game_source s ON s.game_id = g.id
         WHERE g.purge_after IS NULL AND g.merged_into IS NULL",
    )?;
    let rows = rows.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
        ))
    })?;
    for row in rows {
        let (id, name, launcher, external_id) = row?;
        let game = games.entry(id).or_insert_with(|| KnownGame {
            id: GameId(id),
            name,
            sources: Vec::new(),
        });
        if let (Some(launcher), Some(external_id)) = (launcher, external_id) {
            // Le CHECK de la table garantit l'une des formes connues.
            let kind = SourceKind::parse(&launcher).expect("game_source.launcher contraint");
            game.sources.push((kind, external_id));
        }
    }
    Ok(games.into_values().collect())
}

/// Les launchers d'un jeu, parmi ses sources (catalogue, émulateur et ajout
/// à la main n'en sont pas).
fn launchers_of(tx: &rusqlite::Connection, game: i64) -> Result<Vec<Launcher>> {
    let mut stmt = tx.prepare_cached("SELECT launcher FROM game_source WHERE game_id = ?1")?;
    let kinds = stmt.query_map([game], |row| row.get::<_, String>(0))?;
    let mut launchers = Vec::new();
    for kind in kinds {
        if let Some(SourceKind::Launcher(launcher)) = SourceKind::parse(&kind?) {
            launchers.push(launcher);
        }
    }
    Ok(launchers)
}

/// Voir [`Store::game_for_title`], dans la transaction `tx`.
pub(crate) fn game_for_title(
    tx: &rusqlite::Connection,
    title: &Title,
    now_ms: i64,
) -> Result<GameId> {
    KnownGames::default().game_for_title(tx, title, now_ms)
}

/// Les jeux auxquels des titres se rattachent par leur nom, pour une suite
/// de titres dans une même transaction : lus en base au premier titre qui en
/// a besoin, puis tenus à jour de chaque ligne ajoutée. Un import de
/// centaines de titres ne relit plus la base à chacun
/// (docs/perf/import-temps.md).
#[derive(Default)]
struct KnownGames {
    loaded: Option<Vec<KnownGame>>,
}

impl KnownGames {
    fn game_for_title(
        &mut self,
        tx: &rusqlite::Connection,
        title: &Title,
        now_ms: i64,
    ) -> Result<GameId> {
        let exact: Option<i64> = tx
            .prepare_cached(
                "SELECT game_id FROM game_source WHERE launcher = ?1 AND external_id = ?2",
            )?
            .query_row(params![title.source.as_str(), title.external_id], |row| {
                row.get(0)
            })
            .optional()?;
        if let Some(id) = exact {
            return Ok(GameId(id));
        }
        let known = match &mut self.loaded {
            Some(known) => known,
            empty => empty.insert(known_games(tx)?),
        };
        let id = match find_game(title, known) {
            Some(id) => id,
            None => {
                tx.prepare_cached("INSERT INTO game (detected_name, created_at) VALUES (?1, ?2)")?
                    .execute(params![title.name, now_ms])?;
                let id = GameId(tx.last_insert_rowid());
                known.push(KnownGame {
                    id,
                    name: title.name.clone(),
                    sources: Vec::new(),
                });
                id
            }
        };
        tx.prepare_cached(
            "INSERT INTO game_source (game_id, launcher, external_id) VALUES (?1, ?2, ?3)",
        )?
        .execute(params![id.0, title.source.as_str(), title.external_id])?;
        let game = known.iter_mut().find(|game| game.id == id);
        game.expect("jeu connu ou ajouté ci-dessus")
            .sources
            .push((title.source, title.external_id.clone()));
        Ok(id)
    }
}

#[cfg(test)]
mod tests;
