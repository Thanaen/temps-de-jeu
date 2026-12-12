//! Ce que les stats comptent, écrit une seule fois pour toutes les requêtes
//! (l'agent et l'interface doivent s'accorder sur le total du jour).

/// Les sessions comptées, avec leur jeu pour les stats. Il se termine par
/// `WHERE` : l'appelant ajoute ses conditions avec `AND`.
///
/// Alias : `s` (session), `g` (son jeu d'origine), `m` (le jeu où `g` a été
/// fusionné, absent sans fusion), `t` (le jeu pour les stats : `m`, sinon
/// `g`) et `md` (les métadonnées de `t`). Ni la session, ni son jeu, ni le jeu
/// où il a été fusionné ne sont en cours d'effacement. Une session non
/// reconnue n'a pas de jeu d'origine : elle n'y est pas.
pub(crate) const COUNTED_FROM: &str = "FROM session s
     JOIN game g ON g.id = s.origin_game_id
     LEFT JOIN game m ON m.id = g.merged_into
     JOIN game t ON t.id = COALESCE(g.merged_into, g.id)
     LEFT JOIN game_metadata md ON md.game_id = t.id
     WHERE s.purge_after IS NULL AND g.purge_after IS NULL AND m.purge_after IS NULL";

/// Nom affiché du jeu `t` : celui de l'utilisateur, sinon le nom officiel
/// (`md`), sinon le nom détecté.
pub(crate) const GAME_NAME: &str =
    "COALESCE(NULLIF(t.custom_name, ''), NULLIF(md.official_name, ''), t.detected_name)";

/// Condition à ajouter à [`COUNTED_FROM`] pour les sessions comptées du jeu
/// `?1` (le sien et ceux fusionnés dans le sien). La seconde moitié ne change
/// pas le résultat : elle fait passer SQLite par l'index du jeu d'origine
/// plutôt que de lire toutes les sessions (docs/perf/agregats.md).
pub(crate) const OF_GAME: &str = "AND t.id = ?1
     AND s.origin_game_id IN (SELECT id FROM game WHERE id = ?1 OR merged_into = ?1)";

#[cfg(test)]
mod tests {
    use crate::game_detail::{DETAIL_DAYS, DETAIL_SESSIONS};
    use crate::stats::TRACKING_START;

    /// Plan de `sql` : une ligne par étape.
    fn plan(sql: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::Store::open(&dir.path().join("t.db")).unwrap();
        let conn = store.connection();
        let mut statement = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let ones = vec![1; statement.parameter_count()];
        let rows = statement
            .query_map(rusqlite::params_from_iter(ones), |row| {
                row.get::<_, String>(3)
            })
            .unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    /// Garde-fou des agrégats : ni l'accueil ni la fiche d'un jeu ne lisent
    /// toutes les sessions de l'historique.
    #[test]
    fn home_and_game_queries_do_not_read_the_whole_history() {
        for sql in [&*DETAIL_SESSIONS, &*DETAIL_DAYS, &*TRACKING_START] {
            let plan = plan(sql);
            assert!(
                !plan
                    .iter()
                    .any(|step| step == "SCAN s" || step == "SEARCH s"),
                "{sql}\n{plan:#?}"
            );
        }
    }
}
