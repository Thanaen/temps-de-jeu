# Démarrage de l'agent

Passage performance du 2026-12-18 (#147). Secteur : ce que fait l'agent à chaque ouverture de session, sur une base existante, avant son premier sondage (`Agent::start`, `crates/agent/src/run.rs`). Le premier sondage lui-même, qui lit les fichiers voisins des programmes sans indice, est mesuré dans [classement.md](classement.md).

## Banc

`cargo bench -p tdj-agent --bench agent_start -- <base> [exécutions] [processus]` (`crates/agent/benches/agent_start.rs`). La base vient du banc des agrégats ([agregats.md](agregats.md)) : `TDJ_BENCH_KEEP=1 cargo run --release -p tdj-store --example bench-stats -- 5 300 4 1`, soit 5 ans, 300 jeux et 7 255 sessions (10 ans : 14 654 sessions).

Le banc démarre d'abord l'agent une fois sur une copie de la base. La base est alors comme après un premier démarrage : les démarrages suivants, le cas courant, n'ont plus rien à fusionner ni à clore. Chaque exécution recopie ensuite cette base dans un dossier neuf. Le banc chronomètre chaque étape seule (la base déjà ouverte, sauf pour l'ouverture elle-même), puis `Agent::start` en entier, puis `Agent::start` suivi du premier sondage devant 300 processus factices. Il chronomètre aussi la fusion qui suit la clôture d'une session d'un jeu très joué. Il rend la médiane, le minimum et le maximum.

Conditions : conteneur Linux 6.18, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge, fichiers de la base dans le cache du système. Deux séries de 21 exécutions par version sur 5 ans, une série sur 10 ans.

## Ce qui limitait

Sur 5 ans, `Agent::start` prenait 8,2 ms, dont 6,3 ms pour la fusion des sessions d'un même jeu (#110). Les autres étapes : ouverture et migrations 0,3 ms, clôture et purge 1,1 ms, oubli des exclus 0,03 ms.

La fusion lit toutes les sessions closes à chaque démarrage. Sa requête les triait par jeu puis par début (`ORDER BY origin_game_id, started_at, id`). SQLite parcourait l'index des jeux, relisait chaque ligne dans la table, et triait les débuts dans un arbre temporaire. Sans ce tri, la même lecture prend moins de la moitié du temps : 1,9 ms au lieu de 4,5 ms sur une connexion neuve.

La fusion qui suit la clôture d'une session ne doit lire que le jeu de cette session. Mais sa condition, `origin_game_id = COALESCE(?1, origin_game_id)`, n'est pas une égalité pour SQLite. Il parcourait toutes les sessions de tous les jeux, à chaque fermeture d'un jeu, et ce coût grandissait avec l'historique.

## Changement

La fusion de tous les jeux lit la table en un seul parcours, sans `ORDER BY`, et trie les lignes en Rust. La fusion d'un seul jeu passe par l'égalité `origin_game_id = ?1`, que l'index sert directement. La précision de chaque ligne est lue sans copie. Les sorties sont les mêmes : les tests existants de `coalesce` n'ont pas changé.

## Résultats

Médianes des deux séries de 21 exécutions par version, en millisecondes, 5 ans d'historique.

| Étape | Avant | Après |
| --- | --- | --- |
| fusion des sessions | 6,26 – 6,51 | 4,11 – 4,20 |
| fusion d'un jeu à sa clôture | 0,56 – 0,60 | 0,24 – 0,27 |
| `Agent::start` | 8,21 – 9,46 | 6,36 – 6,88 |
| `Agent::start` + premier sondage | 10,34 – 10,75 | 8,35 – 8,40 |

Sur 10 ans, une série par version (médianes) : fusion 13,9 → 8,6 ms, fusion à la clôture 1,06 → 0,50 ms, `Agent::start` 16,2 → 11,4 ms.

La fusion au démarrage gagne 35 à 38 %, et `Agent::start` 22 à 30 %. À la clôture d'un jeu, la fusion ne lit plus que ses sessions, et son coût ne dépend plus de l'historique des autres jeux.

En valeur absolue, le gain est de 2 ms par démarrage sur 5 ans et de 5 ms sur 10 ans. Sur un vrai bureau, le premier sondage reste le plus long : il prend 87 ms sur le banc du classement, à cause de ses lectures de fichiers. Le banc de ce passage ne lit aucun fichier, car ses processus sont factices.

## Ce qui reste

- **Fusion au démarrage** (4,2 ms sur 5 ans) : presque tout le temps est dans SQLite, qui décode chaque session close (71 % des instructions sous callgrind, dans `sqlite3VdbeExec`). Le coût suit la longueur de l'historique. Pour l'éviter, il faudrait ne refusionner que les sessions écrites depuis le dernier démarrage. Cela change ce que la fusion garantit (#110) pour 4 ms par ouverture de session : non retenu.
- **Clôture et purge** (1,1 ms sur 5 ans, 1,9 ms sur 10 ans) : la purge supprime selon plusieurs conditions reliées par `OR`, sans index sur `purge_after`, et parcourt toute la table des sessions. Le coût est faible : laissé. Repris depuis : un index partiel ramène l'étape à 0,3 ms ([effacements.md](effacements.md), #172).
- **Disque froid** : non mesuré. À l'ouverture de session, la base (1 Mo sur 5 ans) est lue depuis le disque une fois.

## Garde-fous

- `coalesce::tests::merging_after_a_close_reads_only_that_game` compte les pas de la machine virtuelle de SQLite pendant la fusion qui suit une clôture. Il compare un historique de 200 jours et un de 2 000 jours d'un autre jeu. Le compte est de 200 pas dans les deux cas. Sur l'ancien code, il passe de 1 621 à 12 421 pas, et le test échoue.
- La fusion au démarrage n'a pas de garde-fou propre : un `ORDER BY` remis dans la requête ne ferait échouer aucun test. Un comptage de pas ne distingue pas le tri du parcours, et le libellé des plans de SQLite change d'une version à l'autre. Le banc reste la mesure.
- Les tests de `coalesce` vérifient que la fusion donne les mêmes sessions qu'avant, d'un jeu à l'autre comme d'une clôture à l'autre.
