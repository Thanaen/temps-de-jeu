-- La source qu'une demande de métadonnées a trouvée sans le jeu : elle
-- n'est plus redemandée, la source suivante du jeu l'est (un jeu GOG
-- inconnu du relais prend la jaquette que Heroic a en cache).
ALTER TABLE game_source ADD COLUMN metadata_unknown INTEGER NOT NULL DEFAULT 0
    CHECK (metadata_unknown IN (0, 1));

-- Avant : la première source d'un jeu, dans l'ordre de l'agent (Steam, GOG,
-- Lutris, Heroic), répondait « inconnu » pour le jeu entier. Elle est
-- marquée, et le jeu qui a encore une source à demander est redemandé.
UPDATE game_source SET metadata_unknown = 1
WHERE rowid IN (
    SELECT (SELECT s.rowid FROM game_source s
            WHERE s.game_id = md.game_id
              AND s.launcher IN ('steam', 'gog', 'lutris', 'heroic')
            ORDER BY CASE s.launcher
                         WHEN 'steam' THEN 0 WHEN 'gog' THEN 1
                         WHEN 'lutris' THEN 2 ELSE 3 END
            LIMIT 1)
    FROM game_metadata md
    WHERE md.status = 'unavailable'
);

DELETE FROM game_metadata
WHERE status = 'unavailable'
  AND EXISTS (SELECT 1 FROM game_source s
              WHERE s.game_id = game_metadata.game_id
                AND s.launcher IN ('steam', 'gog', 'lutris', 'heroic')
                AND s.metadata_unknown = 0);
