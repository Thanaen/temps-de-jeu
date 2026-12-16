# Sobriété de l'agent (SC-006)

T074 (#68). Secteur : l'agent seul, fenêtre fermée, sur une heure. Budget : moins de 1 % d'un cœur et moins de 50 Mo de mémoire résidente en moyenne sur une heure de jeu (SC-006).

Deux bancs se complètent :

- `benches/agent_idle.rs` (tdj-agent) joue une heure simulée en une fraction de seconde. Il compte exactement ce que l'agent fait en une heure, sur tous les systèmes, et ses comptages sont gardés en CI.
- `scripts/bench-agent.sh` (voir [boucle-de-suivi.md](boucle-de-suivi.md)) lance le vrai agent sous Linux, en temps réel. Il donne le processeur et la mémoire de tout le processus.

## Heure simulée

`cargo bench -p tdj-agent --bench agent_idle -- [exécutions] [processus]` (5 et 300 par défaut).

L'agent tourne sur les sources factices de `tdj_core::testing` et une vraie base dans un dossier jetable. Le temps est simulé : chaque sondage avance le monde de l'intervalle que l'agent demande. Deux scénarios :

- **jeu** : un jeu Steam au premier plan toute l'heure, l'utilisateur actif ;
- **repos** : aucun jeu.

Dans les deux, 300 processus qui ne sont pas des jeux tournent, pour approcher un bureau réel. Une minute de chauffe précède la mesure : démarrage, migrations, import des launchers et ouverture de la session ne se répètent pas d'heure en heure. Le journal de la base est vidé à la fin de la chauffe.

Le banc compte, sur l'heure :

- les sondages de la boucle de suivi, donc ses réveils ;
- les sondages qui changent au moins une ligne de la base ;
- les trames ajoutées au journal de la base (une page de 4 Kio chacune), comptées par `PRAGMA wal_checkpoint` ;
- les relectures des catalogues des launchers, le travail périodique le plus cher ([classement.md](classement.md)).

Sous Linux, il mesure aussi le temps passé sur un cœur par le fil qui sonde (`/proc/thread-self/schedstat`) et la mémoire résidente gagnée pendant la première heure.

Résultats, 5 exécutions, conteneur Linux, 4 cœurs Xeon à 2,1 GHz :

| Mesure | jeu | repos |
| --- | --- | --- |
| sondages (réveils de la boucle) | 720 (12 par minute) | 360 (6 par minute) |
| sondages qui écrivent en base | 60 | 0 |
| trames du journal | 60 (240 Kio de pages) | 0 |
| relectures des catalogues | 4 | 4 |
| processeur du sondage, médiane (min – max) | 0,0021 % d'un cœur (0,0019 – 0,0026), 105 µs par sondage | 0,0008 % (0,0008 – 0,0009), 82 µs par sondage |
| mémoire résidente gagnée pendant l'heure | 0 Kio | 0 Kio |

Les comptages sont identiques à chaque exécution. Avec un jeu ouvert, l'agent écrit une fois par minute, une trame chaque fois : c'est le plancher de FR-007 (un point de contrôle par minute, voir [ecritures-du-suivi.md](ecritures-du-suivi.md)). Rien d'autre n'écrit. Sans jeu, l'agent n'écrit rien.

Ce que ce processeur ne compte pas : la lecture réelle des processus du système (le gros du coût sous Linux, voir [boucle-de-suivi.md](boucle-de-suivi.md)), les autres fils de l'agent (icône, connexion de l'interface, jaquettes) et la vraie lecture des catalogues sur le disque. Il compte en revanche le monde simulé, qui recopie la liste des 300 processus à chaque sondage. C'est donc le coût de la logique de l'agent (classement, suivi, base), pas celui du processus.

## Vrai agent, Linux

`scripts/bench-agent.sh jeu 5 240` puis `repos 3 120`, 300 processus ajoutés, release de main (5566365), mêmes conditions, sans serveur graphique : premier plan inconnu, donc mesure dégradée. Les valeurs sont ramenées à l'heure.

Une exécution d'une heure entière a été lancée d'abord ; un redémarrage de la machine l'a coupée au bout de 36 minutes. Les séries de 4 minutes la remplacent : l'heure simulée montre que rien ne change d'une minute à l'autre (même travail toutes les minutes, catalogues relus tous les quarts d'heure), et la mémoire ne grandit pas.

Médiane (min – max).

| Mesure | jeu (5 × 240 s) | repos (3 × 120 s) |
| --- | --- | --- |
| processeur (% d'un cœur) | 0,022 (0,021 – 0,022) | 0,011 (0,010 – 0,011) |
| mémoire résidente maximale | 16,6 Mo (16,4 – 17,0) | 15,3 Mo (15,2 – 15,3) |
| réveils par minute, tous fils | 15 (15 – 15,8) | 6 |
| écritures disque par heure | 1 680 Kio (1 680 – 1 920), 120 appels | 0 |
| lectures par heure | 331 Kio, 8 010 appels | 68 Kio, 1 980 appels |

Les réveils et les écritures du vrai agent suivent l'heure simulée. Au repos, 6 réveils par minute : les sondages seuls. Avec un jeu, 15 : les 12 sondages, plus 3 relevés depuis le passage à `synchronous = FULL` (#77, attribués aux `fsync` sans vérification, voir [ecritures-du-suivi.md](ecritures-du-suivi.md)). 1 680 Kio écrits par heure de jeu, comme depuis #77 ; rien au repos. Le processeur du vrai agent est environ 10 fois celui de la logique seule : l'essentiel est la lecture de `/proc`.

L'agent essaie aussi de joindre le relais de l'app (jaquettes, mise à jour), refusé dans ce conteneur : ce sont les lignes d'erreur du journal de l'agent, sans effet sur les mesures.

## Verdict

SC-006 est tenu sous Linux avec une large marge : 0,022 % d'un cœur pour un budget de 1 % (45 fois moins), 16,6 Mo pour 50 Mo (3 fois moins). La mémoire est surtout faite des pages de l'exécutable, qui contient aussi l'interface : sans elle, dans les conditions de ce banc, l'agent pèserait 28 % de moins ([memoire-agent.md](memoire-agent.md)).

Windows et macOS restent à mesurer sur matériel (case « Budget du suivi en arrière-plan mesuré sur les trois OS » de l'epic #8). Le banc simulé y tourne aussi, mais sans processeur ni mémoire : ils se lisent dans `/proc`.

## Garde-fous

`crates/agent/tests/sobriety.rs` rejoue les deux heures simulées en CI, sur les trois systèmes, et vérifie les comptages exacts :

- heure de jeu : 720 sondages, 60 sondages qui écrivent, 60 trames, 4 relectures des catalogues ;
- heure de repos : 360 sondages, aucune écriture, aucune trame, 4 relectures.

Chacun échoue quand la règle qu'il garde change. Un point de contrôle toutes les 30 s donne 120 écritures et 120 trames. Une relecture des catalogues toutes les 5 minutes en donne 12. Un sondage qui ne rend plus la main fait échouer le test au lieu de le bloquer.

Le nombre de réveils compté est celui de la boucle de suivi. Les réveils des autres fils (par exemple la régression de `blocking` 1.7.0, #54) ne se voient qu'au vrai agent ; `idle_blocking_threads_exit` les garde sous Linux.
