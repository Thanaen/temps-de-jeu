# Liste Jeux : lecture de la bibliothèque

Passage performance du 2026-12-30 (#236). Secteur : la lecture de la bibliothèque (`ReadStore::library`) par l'onglet Jeux. L'onglet la fait à son ouverture, puis à chaque écriture de l'agent tant qu'il est affiché, soit une fois par minute pendant une partie ([interface-ouverte.md](interface-ouverte.md)). « Fusionner avec… » la fait aussi à son ouverture. Elle se fait sur le fil de l'interface : tant qu'elle dure, aucune image n'est dessinée.

La lecture rend, pour chaque jeu, son temps actif et sa dernière session. Elle additionne donc toutes les sessions comptées de tous les jeux : son travail grandit forcément avec l'historique ([agregats.md](agregats.md)).

## Banc

`cargo run --release -p tdj-store --example bench-stats -- [années] [jeux] [sessions par jour] [répétitions]`, ligne `library` ([agregats.md](agregats.md) décrit l'historique fabriqué). Dans l'interface : `cargo test --release -p tdj-ui --lib screens::games::tests::bench -- --ignored --nocapture`, qui chronomètre une écriture de l'agent vue depuis l'accueil, puis depuis l'onglet Jeux (plateforme de test de GPUI, sans texte ni GPU : un minimum).

Conditions : conteneur Linux, 4 cœurs, build release, sans autre charge. Séries de 21 exécutions sur 5 ans et 300 jeux (10 922 sessions), et sur 10 ans et 1 000 jeux (21 753 sessions). Les versions mesurées alternent : avant, après, avant, après. Le conteneur varie jusqu'à 30 % d'une série à l'autre : chaque case donne les médianes des deux séries.

## Ce qui limitait

Le temps et la dernière session venaient d'une requête sur les sessions comptées (`COUNTED_FROM`), groupée par jeu. Son plan : `SCAN s`, puis une recherche par clé dans `game` pour le jeu d'origine, le jeu où il a été fusionné et le jeu pour les stats, et une dans `game_metadata`, enfin `USE TEMP B-TREE FOR GROUP BY`. Chaque session coûtait donc quatre recherches et une place dans un tri. Le résultat n'en a besoin que d'une lecture.

Formes mesurées sur la base de 10 ans gardée par `TDJ_BENCH_KEEP=1`, avec le module `sqlite3` de Python (des ordres de grandeur) :

| Forme | Temps |
| --- | --- |
| Requête d'avant, jointures et tri | 14,6 ms |
| Groupée par jeu d'origine, sans jointure, par l'index `session_origin_game` | 7,7 ms |
| La même, sans index (tri de toutes les sessions) | 8,3 ms |
| La même, par un index couvrant (`origin_game_id`, `active_ms`, `started_at`, `utc_offset_min`, `purge_after`) | 2,0 ms |
| Une seule somme sur toutes les sessions, sans groupe | 1,5 ms |

Lire les sessions dans l'ordre de la table coûte peu. Ce qui coûte, ce sont les recherches par session : dans `game`, ou dans la table quand l'index du jeu d'origine guide la lecture. Le tri par jeu coûte aussi. Le 2026-12-12, [agregats.md](agregats.md) avait écarté la forme groupée par l'index du jeu d'origine pour cette raison.

L'index couvrant serait le plus rapide, mais `active_ms` change à chaque point de contrôle : chaque minute de jeu écrirait aussi une page de l'index. Les écritures du suivi en seraient à peu près doublées ([ecritures-du-suivi.md](ecritures-du-suivi.md)). Il n'est pas retenu.

## Changement

`ReadStore::library` lit les sessions non effacées dans l'ordre de la table, sans jointure : jeu d'origine, temps actif, début et décalage local. Il les additionne par jeu d'origine dans une table en mémoire. Il rattache ensuite chaque jeu d'origine au jeu pour les stats avec une lecture de `game`, qui écarte, comme `COUNTED_FROM`, un jeu ou un jeu de fusion qui attend d'être effacé. Une ligne de jeu coûte une recherche au lieu d'une par session.

Un premier prototype, profilé par callgrind, passait 20 % de ses instructions à hacher les identifiants de jeu. Le hachage par défaut de Rust (SipHash) résiste à des clés choisies par un attaquant ; ces identifiants viennent de la base. La table utilise donc une multiplication par une constante impaire, comme FxHash (`IdHasher`, `crates/store/src/library.rs`). Le reste est la lecture des colonnes par rusqlite (environ 30 %) et le parcours de SQLite.

À égalité de début, la dernière session gardée est la première lue. Avant, SQLite gardait celle de son choix.

## Résultats

`library`, en millisecondes (médianes des deux séries) :

| Historique | Avant | Après |
| --- | --- | --- |
| 5 ans, 300 jeux, 10 922 sessions | 6,5 – 6,6 | 1,6 – 1,9 |
| 10 ans, 1 000 jeux, 21 753 sessions | 12,1 – 14,9 | 4,1 |

Lecture 3,4 à 4,1 fois plus rapide sur 5 ans, 3 à 3,6 fois sur 10 ans. Sur le profil « 10 ans » d'[agregats.md](agregats.md) (`10 600 10`, 36 493 sessions), une relecture indépendante a mesuré 20,5–23,1 → 5,8–6,3 ms.

Une écriture de l'agent vue depuis l'onglet Jeux, dans l'interface (millisecondes) :

| Historique | Avant | Après |
| --- | --- | --- |
| 50 jeux, 5 ans | 4,8 – 6,7 | 3,3 – 3,4 |
| 300 jeux, 5 ans | 5,1 – 5,7 | 3,7 – 3,8 |
| 1 000 jeux, 10 ans | 9,4 – 9,7 | 6,1 – 9,8 |

Le reste est le travail de l'écran : trier, filtrer et préparer les lignes. À 1 000 jeux, la seconde série après le changement est dans le bruit du conteneur. Depuis l'accueil, rien ne change (1,5 à 2,5 ms) : l'onglet Jeux caché ne relit pas la bibliothèque.

Les sorties ne changent pas, sauf la dernière session de deux sessions commencées au même instant (voir plus haut) : les tests de sortie de `library` passent sur l'ancien code et sur le nouveau.

## Garde-fou

`the_library_reads_each_session_once` (`crates/store/src/library/tests.rs`) compte les pas de la machine virtuelle de SQLite, sans chronomètre, sur 200 puis 2 000 jours d'historique. Chaque session de plus coûte 10 pas ; avec la requête d'avant, 49. Le test exige au plus 20 : il prend toute jointure et tout tri par jeu. Il ne voit presque pas une lecture guidée par l'index du jeu d'origine (16 pas pour la forme groupée de la deuxième ligne du tableau), dont le coût est dans les recherches de lignes. `the_library_scans_the_sessions_in_table_order` exige donc le plan `SCAN session`. Le hachage en Rust n'a pas de garde-fou.

`the_library_adds_up_the_counted_sessions` compare le temps et la dernière session (instant et décalage) de chaque jeu à une requête sur `COUNTED_FROM` : jeux fusionnés, jeu fusionné qui attend d'être effacé, session effacée, session sans jeu d'origine. Il passe sur l'ancien code et sur le nouveau. Les règles de `COUNTED_FROM` vivent désormais à deux endroits, en SQL et en Rust : sa documentation renvoie à la bibliothèque.

## Ce qui reste

- La lecture reste proportionnelle à l'historique : environ 0,2 µs par session. Pour qu'elle n'en dépende plus, il faudrait des totaux par jeu tenus à jour par l'agent, ou l'index couvrant. Chacun ajoute des écritures à chaque point de contrôle.
- L'onglet Jeux pourrait relire seulement le jeu qui vient de changer. C'est un changement de l'écran, à faire seulement si la lecture redevient visible.
