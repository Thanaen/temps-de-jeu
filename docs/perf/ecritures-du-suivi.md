# Écritures disque du suivi pendant une partie

Passage performance du 2026-12-11 (#76). Secteur : ce que l'agent écrit sur le disque pendant qu'un jeu tourne. FR-007 impose un point de contrôle par minute : un arrêt brutal ne doit pas perdre plus d'une minute de la session en cours. La base est en WAL, `synchronous = NORMAL` : un commit ajoute ses pages au journal sans `fsync`.

## Banc

Le banc de la boucle de suivi, scénario `jeu` (voir [boucle-de-suivi.md](boucle-de-suivi.md)) : `scripts/bench-agent.sh jeu 5 240`. Chaque exécution de 240 s couvre quatre points de contrôle. Les écritures sont `write_bytes` et `syscw` de `/proc/<pid>/io`, ramenées à l'heure.

Conditions de la mesure : conteneur Linux 6.18, 4 cœurs Xeon à 2,1 GHz, 300 processus ajoutés, 5 exécutions par binaire, release de main (10324c3) avant, de la branche après, lancés l'un après l'autre sans autre charge.

## Ce qui limitait

Une trace `strace -f` de l'agent en release, 200 s avec le jeu factice ouvert, montre qu'en dehors du démarrage (migrations, réglages) l'agent n'écrit qu'au point de contrôle. Chacun ajoute deux trames au journal, soit 4 appels `pwrite64` et 8 240 octets :

- la page de la table `session`, attendue ;
- la page de l'index partiel `session_open ON session (is_open) WHERE is_open = 1`.

La valeur de `is_open` ne change pas au point de contrôle. Mais la requête la citait (`SET …, is_open = ?6`), et SQLite réécrit tout index qui contient une colonne du SET, même à valeur égale.

`write_bytes` compte des pages de 4 Kio du cache. Une trame fait 4 120 octets et chevauche donc deux pages du fichier journal. Les deux trames en touchaient trois, et l'index du journal (`-shm`, projeté en mémoire) trois ou quatre de plus : 28 Kio par point, 1 680 Kio par heure.

## Changement

Le point de contrôle et la clôture sont deux requêtes (`crates/store/src/write.rs`). Seule la clôture écrit `is_open = 0`. Une session restée ouverte après un arrêt brutal est toujours close au démarrage suivant à son dernier point (`close_open_sessions`).

## Résultats

Médiane (min – max), 5 exécutions de 240 s.

| Mesure | Avant | Après |
| --- | --- | --- |
| écritures disque par heure | 1 680 Kio (1 680 – 1 920) | 1 200 Kio (1 200 – 1 200) |
| appels d'écriture par heure | 240 | 120 |
| trames de journal par point de contrôle | 2 (8 240 octets) | 1 (4 120 octets) |
| CPU (% d'un cœur) | 0,023 (0,022 – 0,024) | 0,023 (0,021 – 0,024) |

Le volume écrit baisse de 29 %, les appels de moitié, sur chaque exécution. Le processeur ne change pas. La mémoire résidente maximale (18,4 Mo avant, 16,1 Mo après) varie de 2 Mo d'une série à l'autre, comme relevé dans boucle-de-suivi.md : la requête n'y est pour rien. Ce n'est pas ×10 : FR-007 fixe un commit par minute, et un commit coûte au moins une trame.

## Ce qui reste

20 Kio par point : la trame (deux pages du journal) et l'index du journal (trois pages : en-tête, numéro de page de la trame, case de la table de hachage). Les pistes écartées, toutes sous le seuil de 20 % ou contraires à la spec :

- écrire moins souvent : FR-007 l'interdit ;
- tenir l'index du journal en mémoire (`locking_mode = EXCLUSIVE`) : l'interface, un autre processus, ne pourrait plus lire la base ;
- réduire la taille des pages de la base : une trame de 1 048 octets tient le plus souvent dans une page du cache, soit environ 4,25 pages par point au lieu de 5 (15 %), pour une base à reconstruire hors WAL (`VACUUM`) ;
- supprimer l'index `session_open`, qui ne sert qu'au démarrage (`close_open_sessions`) : il coûte une trame à l'ouverture et une à la clôture d'une session, deux par partie contre 60 par heure de points de contrôle.

1,2 Mo par heure de jeu reste négligeable pour un SSD.

Relevé au passage, hors de ce secteur : avec `synchronous = NORMAL`, un point de contrôle n'est pas forcé sur le disque, et une coupure de courant peut perdre plus d'une minute (#77).

## Garde-fou

`a_checkpoint_adds_a_single_wal_frame` (tdj-store) : journal vidé, un point de contrôle y laisse exactement une trame (`PRAGMA wal_checkpoint` la compte). C'est un comptage, pas un chronomètre. Il échoue avec `is_open` remis dans le SET (deux trames). Il garde aussi contre un futur index sur une colonne écrite à chaque point.
