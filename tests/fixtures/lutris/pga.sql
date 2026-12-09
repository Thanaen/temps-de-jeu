-- Table `games` de pga.db, colonnes de lutris/database/schema.py. Lutris
-- n'écrit pas `executable` : l'exécutable est dans games/<configpath>.yml.
CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, sortname TEXT, slug TEXT, installer_slug TEXT, parent_slug TEXT, platform TEXT, runner TEXT, executable TEXT, directory TEXT, updated DATETIME, lastplayed INTEGER, installed INTEGER, installed_at INTEGER, year INTEGER, configpath TEXT, has_custom_banner INTEGER, has_custom_icon INTEGER, has_custom_coverart_big INTEGER, playtime REAL, service TEXT, service_id TEXT, discord_id TEXT, notes TEXT, notes_updated_at INTEGER);
-- Jeu natif : son dossier, et son exécutable relatif à ce dossier.
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (1, 'Forge Lointaine', 'forge-lointaine', 'Linux', 'linux', '/home/joueur/Games/forge-lointaine', 1, 12.5, 'forge-lointaine-1700000001');
-- Jeu Windows sous Wine : le dossier est le préfixe, l'exécutable y est relatif.
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (2, 'Brumes de Givre', 'brumes-de-givre', 'Windows', 'wine', '/home/joueur/Games/brumes-de-givre/', 1, 0.25, 'brumes-de-givre-1700000002');
-- Désinstallé.
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (3, 'Vieux Phare', 'vieux-phare', 'Linux', 'linux', '/home/joueur/Games/phare', 0, 3.0, 'vieux-phare-1700000003');
-- Lancé par Steam : reste à Steam.
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, service, service_id) VALUES (4, 'Cité Engloutie', 'cite-engloutie', 'Linux', 'steam', '', 1, 40.0, 'steam', '1234560');
-- Ajouté à la main : pas de dossier, un exécutable absolu ; jamais joué.
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (5, 'Carte Mystère', 'carte-mystere', 'Linux', 'linux', '', 1, NULL, 'carte-mystere-1700000005');
-- Un launcher installé sous Wine, et un jeu importé de lui, qui reprend sa
-- configuration (même exécutable).
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (6, 'Portail Bleu', 'portail-bleu', 'Windows', 'wine', '/home/joueur/Games/portail-bleu', 1, 1.0, 'portail-bleu-1700000006');
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath, service, service_id) VALUES (7, 'Tour de Garde', 'tour-de-garde', 'Windows', 'wine', '/home/joueur/Games/portail-bleu', 1, NULL, 'tour-de-garde-1700000007', 'portail', 'tdg');
-- Deux jeux natifs dans un même dossier.
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (8, 'Duo Nord', 'duo-nord', 'Linux', 'linux', '/home/joueur/Games/duo', 1, NULL, 'duo-nord-1700000008');
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (9, 'Duo Sud', 'duo-sud', 'Linux', 'linux', '/home/joueur/Games/duo', 1, NULL, 'duo-sud-1700000009');
-- Jeu installé par le launcher Wine sous son propre dossier ; chemin long (replié
-- par PyYAML) et accentué (échappé).
INSERT INTO games (id, name, slug, platform, runner, directory, installed, playtime, configpath) VALUES (10, 'La Ville Engloutie de l''Été', 'ville-engloutie', 'Windows', 'wine', '/home/joueur/Games/portail-bleu', 1, NULL, 'ville-engloutie-1700000010');
