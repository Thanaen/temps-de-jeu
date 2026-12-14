# Ouverture de l'app

Passage performance du 2026-12-15 (#123). Secteur : le temps entre le lancement de l'interface et l'accueil lisible. Budget : moins de 3 s (SC-005).

## Banc

`scripts/bench-ouverture.sh <binaire> <base>|vide chaud|froid [exécutions]` lance la vraie interface sous Xvfb, dans un dossier de données neuf à chaque exécution. Il capture la fenêtre en boucle avec `xwd`, environ une image toutes les 15 ms, pendant 6 s. Il rend deux instants, comptés depuis le lancement :

- **première image peinte** : la première capture qui n'est pas d'une seule couleur. Une fenêtre affichée mais pas encore peinte est noire.
- **image stable** : la première capture à partir de laquelle plus rien ne change.

Pour chacun, le banc donne la médiane, le minimum et le maximum. Il fait varier deux choses :

- **la base** :
  - historique synthétique de 5 ans (300 jeux, 4 sessions par jour, 7 255 sessions), créé par `bench-stats` avec `TDJ_BENCH_KEEP=1` (voir [agregats.md](agregats.md)), l'accès à Internet coupé. Le banc décale l'historique pour qu'il finisse aujourd'hui, afin que l'accueil montre une semaine remplie : graphique, « Les plus joués » ;
  - ou base vide, créée par l'agent.
- **l'agent** :
  - **chaud** : déjà lancé, comme après l'ouverture de session ;
  - **froid** : c'est l'interface qui le lance.

Le banc ne touche ni aux données ni aux réglages de l'utilisateur. Il ne vise que l'agent dont le dossier de données est le sien.

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge, cache disque chaud. Sous Xvfb, le rendu est logiciel (llvmpipe).

## Résultats

10 exécutions par cas :

| Base | Agent | Première image peinte (médiane, min – max) | Image stable (médiane, min – max) |
| --- | --- | --- | --- |
| 5 ans | chaud | 456 ms (428 – 473) | 466 ms (433 – 483) |
| 5 ans | froid | 480 ms (435 – 512) | 488 ms (449 – 515) |
| vide | chaud | 446 ms (425 – 459) | 459 ms (425 – 474) |
| vide | froid | 467 ms (430 – 486) | 475 ms (443 – 499) |

Ce que montrent les captures :

- La fenêtre apparaît, noire, vers 0,18 s.
- La première image peinte est déjà l'accueil complet : onglets, bandeau du suivi, total du jour, semaine, graphique et « Les plus joués ».
- Quand elle diffère de l'image stable, c'est d'une capture : le bandeau « Suivi actif » arrive dans une place déjà réservée, et rien ne bouge.

L'accueil est donc lisible en moins de 0,5 s, environ 6 fois sous le budget.

Les captures ne faussent pas la mesure. Avec une pause de 100 ms entre deux captures (`TDJ_BENCH_PAUSE_MS=100`, 5 exécutions), la première image peinte arrive à 481 ms (475 – 489).

## Ce qui limite

- **Ni la taille de la base ni l'agent.**
  - Une base de 5 ans et une base vide sont à 10 ms près. Les agrégats de l'accueil prennent 0,2 ms ([agregats.md](agregats.md)).
  - Lancer l'agent en plus (cas froid) ajoute 15 à 25 ms en médiane, moins que l'écart entre deux exécutions.
  - L'interface se connecte au socket de l'agent et reçoit l'état en direct 17 ms après son lancement, avant même l'ouverture de la fenêtre (relevé avec `strace`).
- **Le démarrage de GPUI et le premier rendu.** Entre le lancement et la fenêtre peinte, `strace` montre trois choses, sans profil plus fin.
  - **La recherche du pilote Vulkan** (llvmpipe ici).
  - **Le moteur de texte de GPUI sous Linux** (cosmic-text). Il lit l'en-tête de toutes les polices du système au démarrage. Puis, pour chaque combinaison de famille et de graisse demandée, il rouvre chaque fichier de police du système (`cosmic_text::FontMatchKey::new` par `fontdb::Database::with_face_data`, pile relevée avec `strace -k`) : environ 300 ouvertures de fichiers ici, avec une soixantaine de polices installées. Ce coût croît avec le nombre de polices installées. Il est propre à Linux : Windows et macOS passent par les moteurs de texte du système.
  - **Notre première mise en page et son rendu logiciel.**

## Décision

Aucun changement de code. Le budget est tenu avec une marge d'environ 6.

Le seul levier repéré de notre côté serait de demander moins de combinaisons de famille et de graisse : deux familles en trois graisses, fixées par le design system. Mais nous n'avons pas mesuré ce que chaque combinaison coûte hors `strace`. Le gain resterait sous Linux, dans un temps déjà loin du budget.

Reste à mesurer sur matériel, avec une vraie carte graphique :

- Windows et macOS ;
- un premier lancement à froid après redémarrage, cache disque vide (le conteneur ne permet pas de le vider) ;
- un poste Linux avec beaucoup de polices installées.
