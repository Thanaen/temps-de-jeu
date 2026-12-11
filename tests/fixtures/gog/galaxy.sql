-- Extrait de la base de GOG Galaxy 2.0 (galaxy-2.0.db), table GameTimes :
-- temps par compte et par jeu, en minutes. Galaxy y range aussi les jeux
-- des boutiques reliées (steam_…, epic_…).
CREATE TABLE GameTimes (
    userId INTEGER NOT NULL,
    releaseKey TEXT NOT NULL,
    minutesInGame INTEGER NOT NULL,
    PRIMARY KEY (userId, releaseKey)
);
INSERT INTO GameTimes VALUES
    (1, 'gog_1207664663', 125),
    (2, 'gog_1207664663', 5),
    (1, 'gog_1495134320', 0),
    (1, 'steam_292030', 600),
    (1, 'epic_Fortnite', 30),
    (1, 'goggle_1', 40);
