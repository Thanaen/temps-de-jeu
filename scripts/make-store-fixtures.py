"""Fabrique les bases de `pkg/store/testdata/` avec le vrai SQLite.

Usage : python scripts/make-store-fixtures.py

`v1.db` à `v5.db` tiennent les mêmes données, écrites à la version 1 du schéma puis
migrées par SQLite jusqu'à la leur, comme chez un utilisateur de l'app en Rust.
`v5-journal.db` est la dernière, laissée par un arrêt brutal : une partie en cours
n'est encore que dans son journal, `v5-journal.db-wal`.

Le schéma vient de `pkg/store/migrations/`. Le résultat dépend de la version de SQLite de
Python : inutile de relancer ce script sans raison, une base d'avant ne change pas.
"""

import pathlib
import re
import shutil
import sqlite3
import tempfile

STORE = pathlib.Path(__file__).resolve().parent.parent / "pkg" / "store"

# Les quatre cas de la migration 3 : boutique Steam seule, Steam avant GOG, GOG quand un
# launcher local connaît aussi le jeu, et un jeu qui a déjà ses métadonnées.
DATA = """
INSERT INTO game (id, detected_name, custom_name, merged_into, created_at, purge_after) VALUES
    (1, 'Astérie', NULL, NULL, 1796000000000, NULL),
    (2, 'orbite.exe', 'L''orbite « basse »', NULL, 1796000000001, NULL),
    (3, 'Prototype Lumen', NULL, 1, 1796000000002, NULL),
    (4, 'Brume', NULL, NULL, 1796000000003, 1796500000000);
INSERT INTO game_source (game_id, launcher, external_id) VALUES
    (1, 'gog', '30'), (1, 'heroic', 'asterie'), (1, 'steam', '20'),
    (2, 'heroic', '1207'), (2, 'gog', '1207'),
    (3, 'steam', '10'),
    (4, 'steam', '40'), (4, 'catalog', 'brume');
INSERT INTO program (id, identity, display_name, state, game_id, decided_by_user, purge_after) VALUES
    (1, 'steam:20', 'Asterie.exe', 'game', 1, 0, NULL),
    (2, 'c:/jeux/orbite.exe', 'orbite.exe', 'game', 2, 1, NULL),
    (3, 'c:/jeux/lumen.exe', 'lumen.exe', 'game', 3, 0, NULL),
    (4, 'c:/outils/blender.exe', 'blender.exe', 'unrecognized', NULL, 0, NULL),
    (5, 'c:/outils/discord.exe', 'discord.exe', 'dismissed', NULL, 1, NULL);
INSERT INTO session (id, program_id, origin_game_id, started_at, ended_at, local_date,
                     utc_offset_min, active_ms, launched_ms, detection, precision, is_open,
                     purge_after) VALUES
    (1, 1, 1, 1796414400000, 1796421600000, '2026-12-04', 60, 7000000, 7200000, 'launcher:steam', 'full', 0, NULL),
    (2, 2, 2, 1796425200000, 1796428800000, '2026-12-04', 60, 3600000, 3600000, 'user', 'full', 0, NULL),
    (3, 3, 3, 1796508000000, 1796509800000, '2026-12-05', 60, 0, 1800000, 'catalog', 'degraded', 0, NULL),
    (4, 4, NULL, 1796508000000, 1796511600000, '2026-12-05', 60, 3000000, 3600000, 'heuristic', 'full', 0, NULL),
    (5, 1, 1, 1796511600000, 1796511600000, '2026-12-06', 60, 0, 0, 'launcher:steam', 'full', 0, 1796500000000);
INSERT INTO prior_time (game_id, launcher, total_ms, imported_at) VALUES
    (1, 'steam', 151200000, 1796000000000), (3, 'gog', 3600000, 1796000000000);
INSERT INTO game_metadata (game_id, official_name, cover_file, status, last_attempt_at) VALUES
    (1, NULL, NULL, 'unavailable', 1796000000000), (2, NULL, NULL, 'unavailable', 1796000000000),
    (3, NULL, NULL, 'unavailable', 1796000000000), (4, 'Brume', '4-1796.jpg', 'fetched', 1796000000000);
INSERT INTO setting (key, value) VALUES ('internet_access', '0');
INSERT INTO app_state (key, value) VALUES ('prior_time_imported_at', '1796000000000');
"""

PLAYING = """
INSERT INTO session (id, program_id, origin_game_id, started_at, ended_at, local_date,
                     utc_offset_min, active_ms, launched_ms, detection, precision, is_open,
                     placed_ms) VALUES
    (6, 2, 2, 1796598000000, 1796599800000, '2026-12-07', 60, 1500000, 1800000, 'user', 'full', 1, 900000);
INSERT INTO friend (id, launcher, external_id, name) VALUES (1, 'steam', '9', 'Ada');
INSERT INTO session_friend (session_id, friend_id, together_ms, possible_ms) VALUES (6, 1, 900000, 0);
"""


def migrations() -> list[str]:
    files = sorted((STORE / "migrations").glob("0*.blood"))
    return [re.search(r'= r"(.*)"\n\Z', f.read_text("utf-8"), re.S)[1] for f in files]


def open_as_the_agent(path: pathlib.Path) -> sqlite3.Connection:
    base = sqlite3.connect(path, isolation_level=None)
    for pragma in ("journal_mode = WAL", "synchronous = FULL", "foreign_keys = ON"):
        base.execute(f"PRAGMA {pragma}")
    return base


def main() -> None:
    out = STORE / "testdata"
    out.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        path = pathlib.Path(scratch) / "t.db"
        base = open_as_the_agent(path)
        for version, step in enumerate(migrations(), start=1):
            base.executescript(f"BEGIN;\n{step}\nPRAGMA user_version = {version};\nCOMMIT;")
            if version == 1:
                base.executescript(DATA)
            base.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            shutil.copyfile(path, out / f"v{version}.db")
        base.executescript(f"BEGIN;\n{PLAYING}\nCOMMIT;")
        for suffix in ("", "-wal"):
            shutil.copyfile(f"{path}{suffix}", out / f"v5-journal.db{suffix}")
        base.close()


if __name__ == "__main__":
    main()
