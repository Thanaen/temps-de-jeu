# Export de l'historique

Passage performance du 2026-12-20 (#164). Secteur : l'export de l'historique en CSV et en JSON (FR-031), sur un long historique. Le bouton Exporter des Réglages lit la base sur le fil de l'interface (`ReadStore::export`). La mise en forme (`Export::files`) et l'écriture des fichiers se font ensuite hors de ce fil (`crates/ui/src/screens/settings/export.rs`).

## Banc

`cargo run --release -p tdj-store --example bench-stats -- [années] [jeux] [sessions par jour] [répétitions]` génère un historique synthétique et reproductible, puis chronomètre chaque requête. Le banc des agrégats ([agregats.md](agregats.md)) gagne trois lignes et les tailles des fichiers :

- `export (lecture)` : `ReadStore::export`, ce que paie le fil de l'interface ;
- `export csv` et `export json` : `Export::files` dans chaque format, hors du fil de l'interface ;
- la taille de chaque fichier écrit.

Mesures avec un build release : `-- 5 300 6 21` (300 jeux, 6 sessions par jour en moyenne, 21 exécutions par série) et `-- 10 300 6 21`, cinq séries sur 5 ans, quatre sur 10 ans. Le « 10 ans » d'[agregats.md](agregats.md) est une autre base (`10 600 10`, 36 493 sessions). Les données du banc n'ont ni temps antérieur, ni fusion, ni jeu en attente d'effacement : seul le fichier des sessions a une taille notable. Machine : conteneur Linux, 4 cœurs Xeon à 2,3 GHz. Valeurs en millisecondes : les médianes des séries, et entre parenthèses le minimum et le maximum de toutes les exécutions.

## Résultats

| Historique | Lecture | CSV | JSON | Fichiers |
| --- | --- | --- | --- | --- |
| 5 ans (10 922 sessions) | 11,8 à 12,8 (11,5 – 13,4) | 4,4 à 4,7 (4,3 – 4,8) | 20,6 à 25,3 (19,8 – 27,5) | CSV 1,1 Mo, JSON 3,0 Mo |
| 10 ans (21 753 sessions) | 23,6 à 25,2 (22,9 – 27,2) | 8,6 à 9,2 (8,3 – 9,6) | 47,5 à 58,3 (43,6 – 63,7) | CSV 2,1 Mo, JSON 5,8 Mo |

Les tailles sont en Kio et Mio (le banc écrit « Ko » pour des Kio). Tout croît en proportion du nombre de sessions : environ 1,1 µs par session pour la lecture et 0,4 µs pour le CSV. Le JSON coûte de 1,9 à 2,7 µs par session et varie d'une série à l'autre bien plus que le reste, sans que le code change ; une relecture indépendante sur la même machine a trouvé des médianes de 26 à 29 ms sur 5 ans et de 68 ms sur 10 ans. La cause de cet écart n'est pas établie. Le pic de mémoire résidente du banc (VmHWM, lu par `getrusage`) est d'environ 69 Mio sur 10 ans, presque tout pour l'arbre JSON ; l'app alloue la même chose, brièvement, hors du fil de l'interface.

## Ce qui limite

La lecture se partage entre SQLite et la conversion en Rust. Mesuré sur la base de 5 ans gardée par `TDJ_BENCH_KEEP=1`, avec le module `sqlite3` de Python (SQLite 3.53.1, le banc embarque 3.54.1), en parcourant toutes les lignes de chaque requête :

- la requête des sessions de `ReadStore::export` coûte environ 8 ms, contre 0,8 ms pour un simple parcours de la table `session`. Chaque session passe par trois recherches de jeu (son jeu, celui qui l'a absorbé, le jeu affiché) et par la condition « en attente d'effacement » du jeu affiché, qui évalue une à trois sous-requêtes par ligne ;
- remplacer cette condition par `t.id IN (<jeux visibles>)` fait passer la requête de 7,9 à 5,6 ms (−30 %), une jointure sur une liste matérialisée à 5,9 ms, et la retirer tout à fait à 4,8 ms : les recherches de jeu restent ;
- le tri par début de session pèse peu (environ 1 ms) ;
- le reste, environ 4 ms, se passe en Rust, déduit par soustraction et non mesuré seul : lecture des colonnes par rusqlite, trois textes alloués par session (date locale, détection, précision), contrôle des dates, et dans le banc la libération de l'`Export`, que l'app fait hors du fil de l'interface (la mesure surestime donc un peu).

La mise en forme du JSON coûte environ cinq fois celle du CSV (deux à trois fois par octet écrit), hors du fil de l'interface.

## Décision

Aucun changement de code. Le fil de l'interface est bloqué 12 ms sur 5 ans d'historique, 25 ms sur 10 ans, une fois par clic sur Exporter : une ou deux images à 60 Hz, loin des 100 ms au-delà desquels on admet d'habitude qu'une réponse ne paraît plus immédiate (repère courant, la spec ne fixe pas de budget pour ce geste). La mise en forme, la partie la plus lourde, ne bloque pas l'interface.

La méthode ([README.md](README.md)) demande un gain d'au moins 20 %. La meilleure variante de la requête gagne environ 2 ms sur les 12 ms de la lecture, soit 17 % : sous le seuil, et elle ferait diverger la requête de l'export de la règle des sessions comptées, `COUNTED_FROM`, partagée par tous les écrans.

Lire l'export hors du fil de l'interface, sur une connexion à part (`ReadStore::open` dans la tâche qui écrit déjà les fichiers), supprimerait tout ce coût, quelle que soit la taille de la base. Ce n'est pas fait maintenant : le gain n'est pas perceptible aujourd'hui, et l'interface garde une seule connexion de lecture, le global `Database`. Ce sera la piste si un historique bien plus long rendait le délai visible.
