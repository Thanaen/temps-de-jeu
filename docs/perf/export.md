# Export de l'historique

Passage performance du 2026-12-20 (#164). Secteur : l'export de l'historique en CSV et en JSON (FR-031), sur un long historique. Le bouton Exporter des Réglages lit la base sur le fil de l'interface (`ReadStore::export`). La mise en forme (`Export::files`) et l'écriture des fichiers se font ensuite hors de ce fil (`crates/ui/src/screens/settings/export.rs`).

## Banc

`cargo run --release -p tdj-store --example bench-stats -- [années] [jeux] [sessions par jour] [répétitions]` génère un historique synthétique et reproductible, puis chronomètre chaque requête. Le banc des agrégats ([agregats.md](agregats.md)) gagne trois lignes et les tailles des fichiers :

- `export (lecture)` : `ReadStore::export`, ce que paie le fil de l'interface ;
- `export csv` et `export json` : `Export::files` dans chaque format, hors du fil de l'interface ;
- la taille de chaque fichier écrit.

Mesures avec un build release, 300 jeux, 6 sessions par jour en moyenne, 21 exécutions par série, quatre séries sur 5 ans et trois sur 10 ans. Machine : conteneur Linux, 4 cœurs Xeon à 2,3 GHz. Valeurs en millisecondes : les médianes des séries, et entre parenthèses le minimum et le maximum de toutes les exécutions.

## Résultats

| Historique | Lecture | CSV | JSON | Fichiers |
| --- | --- | --- | --- | --- |
| 5 ans (10 922 sessions) | 11,8 à 12,8 (11,5 – 13,4) | 4,4 à 4,7 (4,3 – 4,8) | 20,6 à 25,3 (19,8 – 27,2) | CSV 1,1 Mo, JSON 3,0 Mo |
| 10 ans (21 753 sessions) | 23,6 à 25,2 (22,9 – 27,2) | 8,6 à 9,2 (8,3 – 9,4) | 47,5 à 56,7 (43,6 – 63,4) | CSV 2,1 Mo, JSON 5,8 Mo |

Tout croît en proportion du nombre de sessions : environ 1,1 µs par session pour la lecture, 0,4 µs pour le CSV, 2,3 µs pour le JSON. Les dernières séries sont un peu plus lentes en JSON (+20 %) : la machine partagée, pas le code, qui n'a pas changé entre elles. Le processus du banc entier, base générée comprise, ne dépasse pas 68 Mo résidents sur 10 ans.

## Ce qui limite

La lecture se partage entre SQLite et la conversion en Rust. Mesuré sur la base de 5 ans avec le module `sqlite3` de Python :

- la requête des sessions seule, sans rien rendre, coûte 8,2 ms, contre 0,8 ms pour un simple parcours de la table `session`. Chaque session passe par trois recherches de jeu (son jeu, celui qui l'a absorbé, le jeu affiché) et par la condition « en attente d'effacement » du jeu affiché, trois sous-requêtes refaites à chaque ligne ;
- sortir cette condition dans une liste des jeux visibles, calculée une fois, ne fait gagner qu'environ 20 % de la requête : les recherches de jeu restent ;
- le tri par début de session pèse peu (environ 1 ms) ;
- le reste, environ 4 ms, est la conversion des lignes : trois textes alloués par session (date locale, détection, précision).

La mise en forme du JSON passe par un arbre `serde_json::Value`, deux fois plus coûteux que le CSV, mais hors du fil de l'interface.

## Décision

Aucun changement de code. Le fil de l'interface est bloqué 12 ms sur 5 ans d'historique, 25 ms sur 10 ans, une fois par clic sur Exporter : une ou deux images à 60 Hz, sous le seuil où un retard se voit. La mise en forme, la partie la plus lourde, ne bloque pas l'interface. Un gain sur la requête (20 % au mieux sans dupliquer en Rust la règle des sessions comptées, `COUNTED_FROM`) ne se verrait pas.

Si un historique bien plus long rendait ce délai visible, la piste est de lire l'export hors du fil de l'interface, sur une connexion à part (`ReadStore::open` dans la tâche qui écrit déjà les fichiers). Le fil de l'interface n'aurait alors plus rien à payer, quelle que soit la taille de la base.
