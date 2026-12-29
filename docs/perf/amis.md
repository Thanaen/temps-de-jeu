# Amis de jeu : lectures de la fiche et de l'Historique

Passage performance du 2026-12-28 (#227). Secteur : ce que les amis de jeu (#223) ajoutent aux lectures de l'interface. La fiche d'un jeu (`ReadStore::game_detail`) nomme les amis de chaque session et fait le total par ami ; le jour ouvert dans l'Historique (`history_period` avec `HistoryDetail::Day`) nomme les amis de chaque session. Seul le build perso relève les amis : dans un build public, les tables `friend` et `session_friend` restent vides.

## Banc

Le banc des agrégats ([agregats.md](agregats.md)) prend un cinquième argument, la part des sessions qui ont des amis :

`cargo run --release -p tdj-store --example bench-stats -- [années] [jeux] [sessions par jour] [répétitions] [% de sessions avec des amis]`

Avec 10 %, environ une session sur dix reçoit un à trois amis parmi quarante, avec des temps ensemble ou « possibles ». Sur 5 ans, cela fait 2 179 lignes `session_friend`. À 0 %, la valeur par défaut, la base est la même qu'avant. Les lignes mesurées ici sont `game_detail`, la fiche du jeu 1 (323 sessions, l'un des dix favoris du banc), et `history (mois)`, un mois avec son dernier jour ouvert.

Conditions : conteneur Linux, 4 cœurs, build release, sans autre charge. Séries de 31 exécutions sur 5 ans, 300 jeux (10 922 sessions), et de 21 exécutions sur 10 ans, 1 000 jeux (21 753 sessions). Les versions mesurées alternent : avant, après, avant, après.

## Ce qui limitait

L'arrivée des amis a rendu la fiche 55 % plus lente, même sans aucun ami. Sur 5 ans, `game_detail` passe de 0,64 ms (main juste avant #223, 4335108) à 1,0 ms (main après #223). Un prototype sans requête d'amis revient à 0,64–0,67 ms.

La fiche lançait deux requêtes d'amis : les noms par session (`friends_of`), puis les totaux par ami (`game_friends`). Chacune retrouvait les sessions du jeu par une sous-requête, `sf.session_id IN (SELECT s.id FROM session s JOIN game … WHERE … AND t.id = ?1 …)`. SQLite construit d'abord la liste de cette sous-requête (`LIST SUBQUERY` dans le plan), puis cherche chaque identifiant dans `session_friend`. Il relit donc les 323 sessions du jeu, avec les jointures de `COUNTED_FROM`, avant de constater que la table est vide.

Chaque requête coûtait environ 100 à 140 µs, soit environ 250 µs pour les deux. La fiche venait déjà de lire ces mêmes sessions. Ces durées viennent du module `sqlite3` de Python, sur la base gardée par `TDJ_BENCH_KEEP=1` : ce sont des ordres de grandeur.

Mettre les requêtes en cache (`prepare_cached`) ne change rien : le temps est dans l'exécution. Un index sur `game.merged_into` (la sous-requête `under_game` parcourt les 300 jeux) ne change rien non plus.

Quatre formes ont été mesurées de la même façon. Le premier temps est sans ami, le second avec 2 179 lignes d'amis :

| Forme | Sans ami | Avec amis |
| --- | --- | --- |
| Deux requêtes à sous-requête (avant) | 248 µs | 508 µs |
| Une requête à sous-requête, totaux calculés en Rust | 122 µs | 274 µs |
| Jointure menée par `session_friend` | 2 µs | 1 321 µs |
| Une requête sur les identifiants déjà lus (retenue) | 28 µs | 172 µs |

La jointure menée par `session_friend` ne coûte rien sans ami. En revanche, elle parcourt toutes les lignes d'amis de tous les jeux : c'est la pire forme dès que le relevé a servi.

## Changement

`ReadStore::friends_seen` lit en une seule requête les amis des sessions qu'on lui donne, par leurs identifiants : `WHERE sf.session_id IN (1, 2, …)`. Les identifiants sont des entiers lus dans la base, sans rien à échapper. Sans session, il n'y a aucune requête.

`Seen::by_session` rend ensuite les noms de chaque session, et `Seen::totals` rend les totaux par ami. Les deux classent comme les anciennes clauses `ORDER BY` : le temps ensemble décroissant, puis le nom, puis l'identifiant ; pour les totaux, le temps « possible » départage avant le nom.

La fiche et le jour de l'Historique lisent d'abord leurs sessions, puis appellent `friends_seen` sur leurs identifiants. `friends_of` et `game_friends` disparaissent.

Les sorties ne changent pas : les tests des amis passent sans changer leurs assertions (l'un lisait `game_friends`, il lit maintenant la fiche). Un test de plus, `friends_come_most_present_first_then_by_name`, vérifie l'ordre à temps égal, par le nom et, pour les totaux, par le temps « possible » ; il passe avant et après le changement.

## Résultats

Médianes des séries, en millisecondes (la plus basse – la plus haute).

| `game_detail` | Avant | Après |
| --- | --- | --- |
| 5 ans, sans ami | 0,96 | 0,71 – 0,80 |
| 5 ans, 10 % des sessions avec des amis | 1,14 – 1,16 | 0,80 – 0,88 |
| 10 ans, 1 000 jeux, 10 % avec des amis | 1,95 – 2,04 | 1,39 – 1,49 |

La fiche gagne de 17 à 32 % selon les séries : sans ami, elle revient près de son temps d'avant les amis (0,64 ms). `history (mois)` ne change pas de façon mesurable : 0,24–0,29 ms avant comme après. Le jour ouvert ne compte que quelques sessions, et sa sous-requête passait par l'index de la date.

## Garde-fou

`a_game_page_finds_friends_without_reading_other_sessions` (`crates/store/src/friends/tests.rs`) compte les pas de la machine virtuelle de SQLite, sans chronomètre :

- avec un ami sur chacune des sessions d'un autre jeu, la fiche d'un jeu de dix sessions coûte autant sur 2 000 jours que sur 200 (1 419 pas). Une lecture qui parcourt toutes les lignes d'amis, comme la jointure menée par `session_friend`, lui fait coûter 3 767 pas sur 200 jours et 25 367 sur 2 000 ;
- sans ami, `friends_seen` sur les 2 000 sessions d'un jeu coûte moins qu'une relecture de leurs identifiants (16 015 pas contre 34 071). Les anciennes requêtes, qui relisaient ces sessions, ne peuvent plus s'écrire : `friends_seen` ne prend que des identifiants.

## Ce qui reste

- Le relevé du build perso (l'agent interroge Steam une fois par minute, dans un processus à part, puis appelle `Store::add_friends`) n'est pas mesuré ici. Il demande un client Steam et ne tourne que dans le build perso. Ses écritures s'ajoutent à la transaction de chaque relevé, à voir avec [ecritures-du-suivi.md](ecritures-du-suivi.md) sur le PC du mainteneur.
- Une très longue fiche (des milliers de sessions) écrit une longue liste d'identifiants dans la requête. Elle reste bien plus courte que la limite de taille d'une requête SQLite, et son coût suit le nombre de sessions, comme le reste de la fiche.
