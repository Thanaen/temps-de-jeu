-- Les amis vus dans les parties (specs/002-amis-de-jeu/data-model.md).
CREATE TABLE friend (
    id          INTEGER PRIMARY KEY,
    launcher    TEXT    NOT NULL CHECK (launcher IN ('steam')),
    external_id TEXT    NOT NULL,
    -- Le dernier nom vu.
    name        TEXT    NOT NULL,
    UNIQUE (launcher, external_id)
) STRICT;

CREATE TABLE session_friend (
    session_id  INTEGER NOT NULL REFERENCES session (id) ON DELETE CASCADE,
    friend_id   INTEGER NOT NULL REFERENCES friend (id) ON DELETE CASCADE,
    -- Même salon ou même serveur.
    together_ms INTEGER NOT NULL CHECK (together_ms >= 0),
    -- Même jeu au même moment, sans que le launcher permette de trancher.
    possible_ms INTEGER NOT NULL CHECK (possible_ms >= 0),
    PRIMARY KEY (session_id, friend_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX session_friend_friend ON session_friend (friend_id);

-- Temps actif pendant lequel le launcher a dit où était le joueur. NULL : jamais
-- demandé ; 0 : demandé, et le jeu ne l'a jamais dit. Dans les deux cas,
-- l'absence d'ami ne veut pas dire « seul ».
ALTER TABLE session ADD COLUMN placed_ms INTEGER CHECK (placed_ms >= 0);
