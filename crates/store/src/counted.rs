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
