# Classement des programmes

Passage performance du 2026-12-13 (#106). Secteur : ce que coûte à l'agent le classement des processus qu'il observe (`Recognizer::key_for`, `crates/agent/src/recognize.rs`), au-dessus de la liste des processus mesurée dans [boucle-de-suivi.md](boucle-de-suivi.md).

## Banc

`cargo test --release -p tdj-agent --lib recognize::tests::bench -- --ignored --nocapture` (`crates/agent/src/recognize/tests/bench.rs`). Il donne au vrai `Recognizer`, avec une vraie base dans un dossier jetable, les processus d'un bureau synthétique :

- 400 processus, 120 programmes distincts ;
- 12 jeux dans les dossiers de 300 jeux installés qu'un catalogue Steam factice déclare ;
- 108 programmes sans indice dans un dossier de 2 000 fichiers, comme `/usr/bin`.

Il chronomètre trois sondages : le premier, le suivant, et celui qui suit la relecture des catalogues (toutes les 15 minutes). Il donne la médiane et les extrêmes de 11 exécutions. Les variables `TDJ_BENCH_PROCS`, `TDJ_BENCH_IDENTITIES`, `TDJ_BENCH_GAMES`, `TDJ_BENCH_SIBLINGS` et `TDJ_BENCH_RUNS` changent le scénario.

Conditions : conteneur Linux 6.18, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge.

## Ce qui limitait

Un sondage ordinaire ne coûte presque rien : chaque processus calcule son identité et la trouve dans le cache (77 µs pour 400 processus). Le sondage qui suit une relecture des catalogues coûtait en revanche 84 ms, presque autant que le premier.

La relecture retirait du cache les programmes « en attente » (sans indice). Au sondage suivant, ils passaient pour nouveaux, et leurs fichiers voisins étaient relus : 2 000 noms par programme, 108 fois. Avec un dossier vide, le même sondage tombe à 10 ms : les voisins coûtaient 75 ms sur 84. Or ces voisins ne se lisent, par conception, qu'au premier passage d'un programme : ils n'ont rien donné, et une installation par un launcher n'y change rien.

Le banc du suivi en arrière-plan ne le voyait pas : ses 300 processus ajoutés sont le même programme.

## Changement

La relecture garde les programmes en attente dans le cache et les marque à réexaminer, comme les non reconnus. Au sondage suivant, ils sont reclassés avec ce que les catalogues déclarent désormais, sans relire leurs voisins.

Un programme en attente que toute une période entre deux relectures n'a pas vu tourner sort du cache. Le cache ne garde ainsi que les programmes récents, et un programme relancé plus tard est examiné comme neuf, voisins compris.

## Résultats

Médiane (min – max), en millisecondes.

| Sondage | Avant | Après |
| --- | --- | --- |
| premier | 90,6 (85,6 – 100,6) | 86,7 (85,0 – 94,1) |
| suivants | 0,085 (0,076 – 0,142) | 0,072 (0,071 – 0,095) |
| après relecture des catalogues | 84,5 (81,9 – 90,5) | 4,3 (4,2 – 5,5) |

Le sondage qui suit une relecture est 20 fois plus rapide. Sur une heure, cela fait 4 relectures, soit 320 ms de moins, environ 0,009 % d'un cœur. C'est presque la moitié de ce que mesurait la boucle de suivi (0,021 %). Le gain est plus grand quand un processus porte un identifiant Steam que les catalogues ignorent (raccourci hors Steam lancé par Steam) : les catalogues sont alors relus chaque minute.

Les décisions sont les mêmes, à une exception voulue près. Un programme en attente reste en attente tant que rien ne le fait reconnaître, et un jeu que les catalogues déclarent depuis la relecture est reconnu au sondage suivant. L'exception : un fichier apparu à côté d'un programme en attente après son premier passage (`UnityPlayer.dll`, par exemple) était vu à la relecture suivante ; il ne l'est plus tant que le programme tourne. Le plein écran prolongé le fait toujours suivre.

## Ce qui reste

- **Premier sondage** (87 ms, une fois au démarrage de l'agent) : il lit les voisins de chaque programme sans autre indice. C'est le seul moyen de voir Unity, Unreal ou Godot sans regarder le processus (principe IV).
- **Après relecture** (4,3 ms) : surtout le classement, qui compare l'exécutable de chacun des 108 programmes aux dossiers des 300 jeux installés. Sans jeu installé, le même sondage prend 0,65 ms. Un index des dossiers gagnerait encore 4 ms toutes les 15 minutes, environ 0,0005 % d'un cœur : il ne se justifie pas.
- **Mémoire** : le cache garde les programmes en attente vus pendant les deux dernières périodes entre relectures (15 minutes, moins quand un programme nouveau les fait relire plus tôt), comme avant à une période près.

## Garde-fous

- `a_catalog_refresh_does_not_read_the_siblings_again` : un fichier apparu après le premier passage n'est pas vu après une relecture, et le plein écran prolongé fait toujours suivre le programme. Le test échoue sur l'ancien code.
- `a_pending_program_unseen_for_a_whole_refresh_leaves_the_cache` : un programme en attente arrêté sort du cache, et relancé, il est examiné comme neuf.
- `a_catalog_refresh_reexamines_pending_programs_only` : un jeu en attente que Steam déclare après coup est toujours reconnu.
- Le banc vérifie à chaque exécution le nombre de processus suivis.
