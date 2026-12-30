//! Ce que les stats comptent, écrit une seule fois pour toutes les requêtes
//! (l'agent et l'interface doivent s'accorder sur le total du jour). La
//! bibliothèque en a une seconde lecture, en Rust : voir [`COUNTED_FROM`].

/// Les sessions comptées, avec leur jeu pour les stats. Il se termine par
/// `WHERE` : l'appelant ajoute ses conditions avec `AND`.
///
/// Alias : `s` (session), `g` (son jeu d'origine), `m` (le jeu où `g` a été
/// fusionné, absent sans fusion), `t` (le jeu pour les stats : `m`, sinon
/// `g`) et `md` (les métadonnées de `t`). Ni la session, ni son jeu, ni le jeu
/// où il a été fusionné ne sont en cours d'effacement. Une session non
/// reconnue n'a pas de jeu d'origine : elle n'y est pas.
///
/// La bibliothèque applique les mêmes règles en Rust, sans jointure
/// (`ReadStore::played`, crates/store/src/library.rs) : changer l'une
/// demande de changer l'autre. `the_library_adds_up_the_counted_sessions`
/// les compare.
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

/// Les jeux qui s'affichent sous le jeu `?1` : lui et ceux qui y sont
/// fusionnés, en sous-requête. Une macro, pour entrer dans le `concat!` des
/// requêtes constantes.
macro_rules! under_game {
    () => {
        "(SELECT id FROM game WHERE id = ?1 OR merged_into = ?1)"
    };
}
pub(crate) use under_game;

/// Les programmes suivis du jeu `?1` et des jeux fusionnés dans le sien,
/// que « Ce n'est pas un jeu » écarte : ni déjà écartés, ni en cours
/// d'effacement. Une macro, comme [`under_game`].
macro_rules! game_programs {
    () => {
        concat!(
            "FROM program WHERE state <> 'dismissed' AND purge_after IS NULL AND game_id IN ",
            crate::counted::under_game!()
        )
    };
}
pub(crate) use game_programs;

/// Le jeu d'alias `$g` attend d'être effacé : il porte une échéance, ou
/// tous ses programmes sont écartés pendant leur délai d'annulation et il
/// n'a plus de session (la purge l'efface avec eux, `purge.rs`). Il
/// n'existe plus pour l'utilisateur : ni dans Jeux, ni en fiche, ni pour
/// une correction (contracts/ipc.md, `not_found`). Une macro, comme
/// [`under_game`].
macro_rules! awaits_erasure {
    ($g:literal) => {
        concat!(
            "(",
            $g,
            ".purge_after IS NOT NULL
              OR (EXISTS (SELECT 1 FROM program
                          WHERE game_id = ",
            $g,
            ".id AND state = 'dismissed'
                            AND purge_after IS NOT NULL)
                  AND NOT EXISTS (SELECT 1 FROM program
                                  WHERE game_id = ",
            $g,
            ".id AND state <> 'dismissed')
                  AND NOT EXISTS (SELECT 1 FROM session
                                  WHERE origin_game_id = ",
            $g,
            ".id AND purge_after IS NULL)))"
        )
    };
}
pub(crate) use awaits_erasure;

/// Condition à ajouter à [`COUNTED_FROM`] pour les sessions comptées du jeu
/// `?1`. `t.id = ?1` les définit : le jeu pour les stats est `?1`. La
/// condition sur `s.origin_game_id` (le jeu ou un jeu fusionné dans le sien)
/// en découle et ne retire aucune ligne ; elle fait passer SQLite par l'index
/// du jeu d'origine, que `t.id` seul ne permet pas, au lieu de lire toutes les
/// sessions (docs/perf/agregats.md).
pub(crate) const OF_GAME: &str = concat!(
    "AND t.id = ?1
     AND s.origin_game_id IN ",
    under_game!()
);
