-- Table `games` de pga.db, colonnes de lutris/database/schema.py.
CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, sortname TEXT, slug TEXT, installer_slug TEXT, parent_slug TEXT, platform TEXT, runner TEXT, executable TEXT, directory TEXT, updated DATETIME, lastplayed INTEGER, installed INTEGER, installed_at INTEGER, year INTEGER, configpath TEXT, has_custom_banner INTEGER, has_custom_icon INTEGER, has_custom_coverart_big INTEGER, playtime REAL, service TEXT, service_id TEXT, discord_id TEXT, notes TEXT, notes_updated_at INTEGER);
-- Jeu natif, exécutable absolu.
INSERT INTO games (id, name, slug, platform, runner, executable, directory, installed, playtime, configpath) VALUES (1, 'Forge Lointaine', 'forge-lointaine', 'Linux', 'linux', '/home/joueur/Games/forge-lointaine/forge.x86_64', '/home/joueur/Games/forge-lointaine', 1, 12.5, 'forge-lointaine-1700000000');
-- Jeu Windows sous Wine : le dossier est le préfixe, l'exécutable y est relatif.
INSERT INTO games (id, name, slug, platform, runner, executable, directory, installed, playtime, configpath) VALUES (2, 'Brumes de Givre', 'brumes-de-givre', 'Windows', 'wine', 'drive_c/Program Files/Brumes/brumes.exe', '/home/joueur/Games/brumes-de-givre/', 1, 0.25, 'brumes-de-givre-1700000001');
-- Désinstallé.
INSERT INTO games (id, name, slug, platform, runner, executable, directory, installed, playtime) VALUES (3, 'Vieux Phare', 'vieux-phare', 'Linux', 'linux', '/home/joueur/Games/phare/phare', '/home/joueur/Games/phare', 0, 3.0);
-- Lancé par Steam : reste à Steam.
INSERT INTO games (id, name, slug, platform, runner, executable, directory, installed, playtime, service, service_id) VALUES (4, 'Cité Engloutie', 'cite-engloutie', 'Linux', 'steam', NULL, '', 1, 40.0, 'steam', '1234560');
-- Sans dossier, avec un exécutable ; jamais joué.
INSERT INTO games (id, name, slug, platform, runner, executable, directory, installed, playtime) VALUES (5, 'Carte Mystère', 'carte-mystere', 'Linux', 'linux', '/opt/carte-mystere/carte', NULL, 1, NULL);
