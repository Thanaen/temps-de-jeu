# Ouverture de l'app

Passage performance du 2026-12-15. Secteur : le temps entre le lancement de l'interface et l'accueil lisible. Budget : moins de 3 s (SC-005).

## Banc

`scripts/bench-ouverture.sh <binaire> <base>|vide chaud|froid [exécutions]` lance la vraie interface sous Xvfb, dans un dossier de données neuf à chaque exécution. Il capture la fenêtre en boucle avec `xwd`, environ une image toutes les 15 ms, pendant 6 s. Il rend deux instants, comptés depuis le lancement :

- **première image** : la première capture où la fenêtre est peinte. `xwd` échoue tant que la fenêtre n'est pas affichée, si bien que c'est aussi l'instant où elle apparaît.
- **image stable** : la première capture à partir de laquelle plus rien ne change.

Pour chacun, le banc donne la médiane, le minimum et le maximum. Il fait varier deux choses :

- **la base** :
  - historique synthétique de 5 ans (300 jeux, 4 sessions par jour, 7 300 sessions), créé par `bench-stats` avec `TDJ_BENCH_KEEP=1` (voir [agregats.md](agregats.md)) puis copié avec l'accès à Internet coupé ;
  - ou base vide, créée par l'agent.
- **l'agent** :
  - **chaud** : déjà lancé, comme après l'ouverture de session ;
  - **froid** : c'est l'interface qui le lance.

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge, cache disque chaud. Sous Xvfb, le rendu est logiciel (llvmpipe).

## Résultats

10 exécutions par cas :

| Base | Agent | Première image (médiane, min – max) | Image stable (médiane, min – max) |
| --- | --- | --- | --- |
| 5 ans | chaud | 179 ms (166 – 187) | 471 ms (435 – 493) |
| 5 ans | froid | 194 ms (181 – 215) | 491 ms (424 – 523) |
| vide | chaud | 175 ms (160 – 183) | 468 ms (447 – 507) |
| vide | froid | 193 ms (175 – 199) | 466 ms (457 – 532) |

La première image est déjà l'accueil lisible : les onglets, le total du jour, la semaine et son graphique. L'image suivante, environ 0,3 s plus tard, ajoute seulement la ligne « Suivi actif » du bandeau, dans une place déjà réservée : rien ne bouge. L'accueil est donc lisible en moins de 0,2 s, plus de quinze fois sous le budget.

## Ce qui limite

- **Pas nos requêtes ni la taille de la base.** Une base de 5 ans et une base vide donnent les mêmes temps. Les agrégats de l'accueil prennent 0,2 ms ([agregats.md](agregats.md)).
- **Pas l'agent.** Le lancer en plus (cas froid) coûte 15 à 20 ms à la première image. L'interface se connecte au socket de l'agent et reçoit l'état en direct 17 ms après son lancement, avant même l'ouverture de la fenêtre (relevé avec `strace`).
- **GPUI.** Le reste du temps se passe dans le démarrage de GPUI et le premier rendu : la connexion à X, la lecture de toutes les polices du système, le rendu logiciel. Rien de cela n'est dans notre code.
- **Le délai d'environ 0,3 s avant que la ligne du bandeau ne se peigne n'est pas expliqué.** L'état en direct est arrivé bien avant. GPUI redessine la fenêtre à la fréquence de l'écran (`randr`), sans attente côté interface. Le plus probable est la durée d'un rendu logiciel sous Xvfb. Il faudra le revoir sur un vrai matériel avant d'y toucher.

## Décision

Aucun changement de code. Le budget est tenu avec une large marge. Gagner 20 % ne pourrait se faire que dans GPUI.

Reste à mesurer sur matériel, avec une vraie carte graphique : Windows et macOS, ainsi qu'un premier lancement à froid après redémarrage, cache disque vide. Le conteneur ne permet pas de vider ce cache.
