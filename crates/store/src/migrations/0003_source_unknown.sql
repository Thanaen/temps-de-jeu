-- La source qu'une demande de métadonnées a trouvée sans le jeu : elle
-- n'est plus redemandée, la source suivante du jeu l'est (un jeu GOG
-- inconnu du relais prend la jaquette que Heroic a en cache). Le statut
-- 'unavailable' du jeu n'est plus écrit.
ALTER TABLE game_source ADD COLUMN metadata_unknown INTEGER NOT NULL DEFAULT 0
    CHECK (metadata_unknown IN (0, 1));

-- Avant : la première boutique d'un jeu (Steam, puis GOG, l'ordre de
-- `SOURCES` dans agent/covers.rs à cette version) avait répondu « inconnu »
-- pour le jeu entier ; seul le relais répond ainsi. Elle est marquée, et le
-- jeu est redemandé à ses autres sources.
UPDATE game_source SET metadata_unknown = 1
WHERE rowid IN (
    SELECT (SELECT s.rowid FROM game_source s
            WHERE s.game_id = md.game_id AND s.launcher IN ('steam', 'gog')
            ORDER BY s.launcher = 'gog'
            LIMIT 1)
    FROM game_metadata md
    WHERE md.status = 'unavailable'
);

DELETE FROM game_metadata WHERE status = 'unavailable';
