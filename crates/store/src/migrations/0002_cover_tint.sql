-- Teinte de la jaquette (#115) : teinte et chroma OKLCH, calculées par
-- l'agent une fois la jaquette enregistrée. NULL tant qu'elles ne le sont
-- pas ; une chroma nulle pour une jaquette neutre ou illisible.
ALTER TABLE game_metadata ADD COLUMN cover_hue REAL CHECK (cover_hue >= 0 AND cover_hue < 360);
ALTER TABLE game_metadata ADD COLUMN cover_chroma REAL CHECK (cover_chroma >= 0);
