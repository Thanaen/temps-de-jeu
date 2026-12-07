-- Schéma initial (data-model.md). Instants et durées en millisecondes UTC.
-- Les listes de valeurs des CHECK reprennent les formes texte de
-- tdj_core::model ; un test vérifie qu'elles restent d'accord.

CREATE TABLE game (
    id            INTEGER PRIMARY KEY,
    detected_name TEXT    NOT NULL,
    custom_name   TEXT,
    -- Fusion (FR-025), une seule profondeur. Si le jeu cible disparaît,
    -- le jeu fusionné redevient indépendant plutôt que de disparaître.
    merged_into   INTEGER REFERENCES game (id) ON DELETE SET NULL,
    created_at    INTEGER NOT NULL,
    purge_after   INTEGER,
    CHECK (merged_into IS NULL OR merged_into <> id)
) STRICT;

CREATE TABLE game_source (
    game_id     INTEGER NOT NULL REFERENCES game (id) ON DELETE CASCADE,
    launcher    TEXT    NOT NULL CHECK (launcher IN (
        'steam', 'epic', 'gog', 'battlenet', 'ea', 'ubisoft', 'lutris',
        'heroic', 'mac_app_store', 'catalog', 'emulator', 'manual')),
    external_id TEXT    NOT NULL,
    PRIMARY KEY (launcher, external_id)
) STRICT;

CREATE INDEX game_source_game ON game_source (game_id);

CREATE TABLE program (
    id              INTEGER PRIMARY KEY,
    identity        TEXT    NOT NULL UNIQUE,
    display_name    TEXT    NOT NULL,
    state           TEXT    NOT NULL CHECK (state IN ('game', 'unrecognized', 'dismissed')),
    -- Obligatoire pour un jeu. Un programme écarté le garde pendant le délai
    -- d'annulation, pour que l'annulation le remette dans son jeu ; la purge
    -- le vide ensuite (FR-042).
    game_id         INTEGER REFERENCES game (id),
    decided_by_user INTEGER NOT NULL DEFAULT 0 CHECK (decided_by_user IN (0, 1)),
    purge_after     INTEGER,
    CHECK (state <> 'game' OR game_id IS NOT NULL),
    CHECK (state <> 'unrecognized' OR game_id IS NULL)
) STRICT;

CREATE INDEX program_game ON program (game_id);

CREATE TABLE session (
    id             INTEGER PRIMARY KEY,
    program_id     INTEGER NOT NULL REFERENCES program (id),
    -- Jeu au moment de l'enregistrement ; ne suit pas les fusions (FR-025).
    origin_game_id INTEGER REFERENCES game (id),
    started_at     INTEGER NOT NULL,
    ended_at       INTEGER NOT NULL,
    local_date     TEXT    NOT NULL
        CHECK (local_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]'),
    utc_offset_min INTEGER NOT NULL CHECK (utc_offset_min BETWEEN -720 AND 840),
    active_ms      INTEGER NOT NULL,
    launched_ms    INTEGER NOT NULL,
    detection      TEXT    NOT NULL CHECK (
        detection IN ('catalog', 'emulator', 'heuristic', 'user')
        OR detection IN (
            'launcher:steam', 'launcher:epic', 'launcher:gog', 'launcher:battlenet',
            'launcher:ea', 'launcher:ubisoft', 'launcher:lutris', 'launcher:heroic',
            'launcher:mac_app_store')),
    precision      TEXT    NOT NULL CHECK (precision IN ('full', 'degraded')),
    is_open        INTEGER NOT NULL CHECK (is_open IN (0, 1)),
    purge_after    INTEGER,
    -- Les durées viennent d'une horloge monotone, les instants de l'horloge
    -- murale : si celle-ci recule pendant une session, launched_ms peut
    -- dépasser ended_at - started_at. On ne l'interdit donc pas.
    CHECK (0 <= active_ms AND active_ms <= launched_ms AND started_at <= ended_at)
) STRICT;

CREATE INDEX session_local_date ON session (local_date);
CREATE INDEX session_program ON session (program_id);
CREATE INDEX session_origin_game ON session (origin_game_id);
CREATE INDEX session_open ON session (is_open) WHERE is_open = 1;

CREATE TABLE prior_time (
    game_id     INTEGER NOT NULL REFERENCES game (id) ON DELETE CASCADE,
    launcher    TEXT    NOT NULL,
    total_ms    INTEGER NOT NULL CHECK (total_ms >= 0),
    imported_at INTEGER NOT NULL,
    PRIMARY KEY (game_id, launcher)
) STRICT;

CREATE TABLE game_metadata (
    game_id         INTEGER PRIMARY KEY REFERENCES game (id) ON DELETE CASCADE,
    official_name   TEXT,
    cover_file      TEXT,
    status          TEXT    NOT NULL CHECK (status IN ('fetched', 'failed', 'unavailable')),
    last_attempt_at INTEGER NOT NULL
) STRICT;

-- Conservées par « Tout effacer » (FR-026, FR-032).
CREATE TABLE setting (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE app_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
