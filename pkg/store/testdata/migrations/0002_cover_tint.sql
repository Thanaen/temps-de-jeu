-- Teinte de la jaquette (#115), en OKLCH. Trois états : chroma NULL, pas
-- encore lue ; chroma 0 et teinte NULL, jaquette neutre (grise ou
-- illisible) ; sinon teinte et chroma de sa couleur.
ALTER TABLE game_metadata ADD COLUMN cover_chroma REAL CHECK (cover_chroma >= 0);
ALTER TABLE game_metadata ADD COLUMN cover_hue REAL
    CHECK (cover_hue IS NULL OR (cover_hue >= 0 AND cover_hue < 360 AND cover_chroma > 0));
