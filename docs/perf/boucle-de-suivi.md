# Boucle de suivi en arrière-plan (Linux)

Premier passage performance (#46). Secteur : l'agent, fenêtre fermée, qui sonde les processus toutes les 10 s sans jeu et toutes les 5 s pendant une session. Budget SC-006 : moins de 1 % d'un cœur et moins de 50 Mo résidents en moyenne sur une heure de jeu.

## Banc

`scripts/bench-agent.sh [repos|jeu] [exécutions] [secondes] [processus]` lance le vrai agent (`temps-de-jeu --agent`, release) dans un dossier jetable :

- base, socket, `HOME` et une bibliothèque Steam factice (un jeu « Banc ») isolés du reste de la machine ;
- scénario `jeu` : le jeu factice tourne, l'agent ouvre une session et écrit un point de contrôle par minute ; scénario `repos` : aucun jeu ;
- `processus` processus inactifs en plus, pour approcher un bureau réel (environ 390 processus en tout ici).

Après 15 s de chauffe, il mesure pendant la fenêtre : le temps passé sur un cœur (`/proc/<pid>/task/*/schedstat`, à la nanoseconde), les réveils (changements de contexte volontaires, tous fils confondus), la mémoire résidente maximale, les lectures et écritures (`/proc/<pid>/io`). Il donne la médiane et les extrêmes des exécutions. Linux seulement.

Conditions de la mesure : conteneur Linux 6.18, 4 cœurs Xeon à 2,1 GHz, agent lancé en root, sans serveur graphique (premier plan inconnu, mesure dégradée), 300 processus ajoutés, 5 exécutions de 120 s (4 pour « jeu, après »), sans autre charge.

## Ce qui limitait

Avec `sysinfo`, chaque sondage relisait chaque processus de la machine : ouverture du dossier `/proc/<pid>`, lecture de `stat` et de `status`, deux `statx`, et `readlink` de `exe` pour ceux dont l'exécutable restait illisible. Une quinzaine d'appels système et environ 1,4 Kio lus par processus, à chaque sondage, alors que l'agent n'a besoin de lire un processus qu'une fois : son exécutable, son parent et son heure de création ne changent pas (relevé par `strace -f` sur un sondage).

## Changement

`LinuxProcesses` lit `/proc` lui-même (`crates/platform/src/linux/processes.rs`) :

- à chaque sondage, seulement la liste de `/proc` ; l'inode de chaque dossier `/proc/<pid>`, donné par la liste sans appel de plus, signale un pid réutilisé ;
- un processus est lu à sa première apparition : propriétaire du dossier, `stat` (parent, création), `exe` ;
- un processus d'un autre compte, ou un thread du noyau, n'est plus relu ; un processus du compte à l'exécutable illisible (zombie) est relu au sondage suivant ;
- le parent est celui de la première apparition, et l'identifiant Steam trouvé alors est gardé.

`sysinfo` ne sert plus que sous macOS. Sous Windows, l'adaptateur n'ouvrait déjà chaque processus qu'une fois.

## Résultats

Médiane (min – max).

| Scénario | Mesure | Avant | Après |
| --- | --- | --- | --- |
| jeu | CPU (% d'un cœur) | 0,131 (0,125 – 0,136) | 0,021 (0,021 – 0,022) |
| jeu | réveils par minute | 12 | 12 |
| jeu | mémoire résidente max | 13,0 Mo | 11,5 Mo |
| jeu | lectures par heure | 445 Mo, 1,13 million d'appels | 339 Kio, 8 100 appels |
| jeu | écritures disque par heure | 1 680 Kio, 240 appels | 1 680 à 1 920 Kio, 240 appels |
| repos | CPU (% d'un cœur) | 0,067 (0,064 – 0,070) | 0,010 (0,010 – 0,011) |
| repos | réveils par minute | 6 | 6 |
| repos | mémoire résidente max | 11,3 Mo | 10,9 Mo |
| repos | lectures par heure | 221 Mo, 561 000 appels | 69 Kio, 1 980 appels |

Le processeur est divisé par 6 environ, les lectures du système par plus de 1 000. Réveils et écritures sont les mêmes : l'agent écrit les mêmes sessions. Le budget SC-006 était déjà tenu (0,13 % d'un cœur, 13 Mo) ; il l'est maintenant avec une marge de près de 50 sur le processeur.

## Ce qui reste

Le coût restant suit le nombre de processus : la liste de `/proc` à chaque sondage. Le reste du sondage (classement, base, état en direct) ne compte presque plus. Passer sous la liste demanderait des événements de création de processus, écartés par research.md R4 (droits élevés).

## Garde-fous

- `a_process_is_read_once_then_only_listed` (tdj-platform) : un processus déjà vu n'est pas relu au sondage suivant, et ce qui en est dit ne change pas. C'est un comptage, pas un chronomètre.
- Les tests de détection Steam et Wine passent sur la nouvelle source.

## À mesurer ailleurs

Windows et macOS : le banc lit `/proc`. Leur budget reste à mesurer sur matériel (case « Budget du suivi en arrière-plan mesuré sur les trois OS » de l'epic #8). Un agent lancé par un utilisateur, avec un bureau graphique, lit aussi le premier plan et l'inactivité, absents de ce conteneur.
