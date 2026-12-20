# Écritures disque du suivi pendant une partie

Passage performance du 2026-12-11 (#76). Secteur : ce que l'agent écrit sur le disque pendant qu'un jeu tourne. FR-007 impose un point de contrôle par minute : un arrêt brutal ne doit pas perdre plus d'une minute de la session en cours. La base est en WAL, alors avec `synchronous = NORMAL` : un commit ajoute ses pages au journal sans `fsync` (FULL depuis #77, voir plus bas).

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

Avec NORMAL, 20 Kio par point : la trame (deux pages du journal) et l'index du journal (trois pages : en-tête, numéro de page de la trame, case de la table de hachage). Les pistes écartées, toutes sous le seuil de 20 % ou contraires à la spec :

- écrire moins souvent : FR-007 l'interdit ;
- repasser en `synchronous = NORMAL` : FR-007 l'interdit aussi (#77, garde-fou `the_writer_connection_syncs_every_commit`) ;
- tenir l'index du journal en mémoire (`locking_mode = EXCLUSIVE`) : l'interface, un autre processus, ne pourrait plus lire la base ;
- réduire la taille des pages de la base : une trame de 1 048 octets tient le plus souvent dans une page du cache, soit environ 4,25 pages par point au lieu de 5 (15 %), pour une base à reconstruire hors WAL (`VACUUM`) ;
- supprimer l'index `session_open`, qui sert au démarrage (`close_open_sessions`) et, depuis #170, à chaque lecture de l'accueil et de l'Historique (`open_sessions`) : il coûte une trame à l'ouverture et une à la clôture d'une session, deux par partie contre 60 par heure de points de contrôle.

1,2 Mo par heure de jeu (1,7 Mo depuis #77) reste négligeable pour un SSD.

Relevé au passage : avec `synchronous = NORMAL`, un point de contrôle n'était pas forcé sur le disque, et une coupure de courant pouvait perdre plus d'une minute (#77, voir plus bas).

## Garde-fou

`a_checkpoint_adds_a_single_wal_frame` (tdj-store) : journal vidé, un point de contrôle y laisse exactement une trame (`PRAGMA wal_checkpoint` la compte). C'est un comptage, pas un chronomètre. Il échoue avec `is_open` remis dans le SET (deux trames). Il garde aussi contre un futur index sur une colonne écrite à chaque point.

## Deuxième passage : durabilité (#77)

FR-007 couvre aussi l'arrêt brutal de la machine et toute session terminée. En WAL avec `synchronous = NORMAL`, rien ne force un commit sur le disque avant le recopiage du journal dans la base, toutes les 1 000 trames (environ 16 h de jeu) : le système l'écrit quand il veut, en général dans les 30 s sous Linux, sans garantie ni ordre. Une coupure de courant pouvait donc perdre plus d'une minute, ou une session tout juste terminée.

Changement (`crates/store/src/lib.rs`) :

- `synchronous = FULL` : chaque commit de l'agent fait un `fsync` du journal ;
- `fullfsync` : sous macOS, `fsync` ne vide pas le cache du disque, seul `F_FULLFSYNC` le fait ; le réglage est sans effet ailleurs.

Hors démarrage, l'agent fait un commit par minute et par session ouverte (le point de contrôle), un à l'ouverture et un à la clôture de chaque session, et quelques-uns par jour ailleurs (nouveau programme, vérification de mise à jour).

Coût, banc `jeu 5 240` sur main (ab937e1) puis sur la branche, sous Linux, médiane (min – max) :

| Mesure | NORMAL | FULL |
| --- | --- | --- |
| écritures disque par heure | 1 200 Kio (1 200 – 1 200) | 1 680 Kio (1 440 – 1 680) |
| appels d'écriture par heure | 120 | 120 |
| réveils par minute | 12 | 15 (15 – 17) |
| CPU (% d'un cœur) | 0,023 (0,021 – 0,024) | 0,023 (0,023 – 0,024) |

Une exécution de plus sous `strace -f` (255 s de jeu) compte les `fsync` : 6 avec NORMAL, tous au démarrage (migrations) ; 17 avec FULL, dont 13 au démarrage (un par commit des migrations et des réglages) et 4 points de contrôle, un par minute.

Le `fsync` fait aussi écrire au système de fichiers les métadonnées du journal : 8 Kio de plus par minute, et le volume revient à celui d'avant #76. Les réveils en plus viennent de l'attente des écritures bloquantes (attribution non vérifiée). Le processeur ne bouge pas. Le `fsync` se fait dans le fil qui sonde les processus : il faudrait plus de 10 s de blocage, sur un disque saturé, pour que le sondage suivant soit pris pour une mise en veille (FR-053).

Non mesuré : le coût de `F_FULLFSYNC` sous macOS, un vidage complet du cache du disque par minute de jeu.

Limite : un disque ou une machine virtuelle qui ignore les demandes de vidage peut encore perdre des données (research.md R3).

Garde-fou : `the_writer_connection_syncs_every_commit` (tdj-store) vérifie les deux réglages ; un `fsync` ne se teste pas dans un test unitaire, mais un futur passage performance qui reviendrait à NORMAL échouera ici, avec FR-007 pour raison.
