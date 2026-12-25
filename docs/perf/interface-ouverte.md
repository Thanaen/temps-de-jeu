# Interface ouverte au repos

Passage performance du 2026-12-17 (#140). Secteur : ce que coûte la fenêtre ouverte sur l'accueil quand personne n'y touche, avec et sans jeu en cours. C'est le cas d'une fenêtre laissée sur un second écran pendant une partie.

## Banc

`scripts/bench-interface.sh BINAIRE BASE|vide repos|jeu [EXÉCUTIONS] [SECONDES]` (Linux, Xvfb et python3). Le banc copie la base dans un dossier de données neuf et décale son historique pour qu'il finisse aujourd'hui. Il démarre Xvfb, l'agent, puis l'interface, et attend 15 s. Il mesure ensuite pendant SECONDES le temps CPU de l'interface, tous fils confondus (`schedstat`), ses réveils (changements de contexte volontaires) et ceux de son fil principal. Il mesure aussi le CPU et les réveils de Xvfb, qui ne travaille que quand l'interface dessine. Le scénario `jeu` lance le même jeu Steam factice que `bench-agent.sh` et vérifie qu'une session est ouverte. Ce qu'il partage avec `bench-ouverture.sh` et `bench-popover.sh` (dossier de données, base décalée, Xvfb, agent, jeu factice) est dans `scripts/bench_commun.py`.

Conditions de la mesure : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, Xvfb en 1280 × 1000, rendu logiciel (llvmpipe), release de main (c9460f1) et de la branche. Base de 5 ans du banc des agrégats (`TDJ_BENCH_KEEP=1 cargo run --release -p tdj-store --example bench-stats -- 5 300 4 3`, 7 255 sessions, accès à Internet coupé). Trois séries de 60 s par binaire et par scénario, main et la branche en alternance, sans autre charge.

## Ce qui limitait

- **Sans jeu en cours**, l'interface prend 0,65 % d'un cœur et se réveille environ 4 000 fois par minute, presque toutes sur son fil principal. Xvfb ne dessine rien (13 réveils par minute). C'est la boucle de rafraîchissement de GPUI sous X11 (`gpui-pre-linux`, `start_refresh_loop`) : un minuteur à la fréquence de l'écran tourne tant que la fenêtre est visible, et à chaque tour GPUI vérifie s'il faut dessiner, même quand rien n'a changé. Il s'arrête quand la fenêtre est cachée, par exemple sous un jeu en plein écran. Le code de l'app n'y est pour rien.
- **Avec un jeu en cours**, l'interface monte à 2,1 % d'un cœur et Xvfb se réveille plus de 300 fois par minute. Le flux en direct (`crates/ui/src/feed.rs`) avait un minuteur à la seconde qui redessinait toute la fenêtre pendant une session, pour que le bandeau avance. Or les durées s'affichent en heures et minutes, jamais en secondes (`docs/design/design-system.md`, section 2) : 59 redessins sur 60 ne changeaient rien à l'écran. Un essai avec ce minuteur à 60 s ramenait déjà l'interface à 0,77 %.

## Changement

- **Minuteur du flux** (`feed.rs`, `Received::next_change`, avec `DurationParts::until_change` de `tdj-core`, à côté de la règle d'affichage qu'il suit). Il ne se réveille plus chaque seconde, mais quand le temps de la session ou celui du jour passe à la minute suivante. Il ne se réveille que dans la fenêtre où le temps s'interpole, 15 s au plus après un message `live`, que l'agent envoie toutes les 10 s pendant une session (contracts/ipc.md). Chaque message replanifie le minuteur. Hors session, ou si le joueur est absent, il ne tourne pas. Les autres durées de l'écran (semaine, jeux) suivent au plus tard au message suivant. Le passage de « 0 min » à « moins de 1 min » compte aussi.
- **Garde-fous** (`feed/tests.rs`) : `ten_minutes_of_play_redraw_once_per_shown_minute` compte les redessins demandés sur dix minutes de jeu simulées, avec un message toutes les 10 s. Il en attend 60 + 20, un par message et un par minute pour la session et pour le jour. Il en comptait 660 sur main. `a_shown_minute_changes_on_time` vérifie que la session et le jour changent de minute à la milliseconde près, et que rien ne se redessine ensuite sans message. Les deux tests passent par l'horloge simulée de GPUI, qui ne dépend pas de la machine. D'autres tests vérifient directement le prochain changement (session absente, joueur absent, fin de l'interpolation, zéro et valeurs négatives), et `until_change` contre `DurationParts::of`.

## Résultats

Médiane des trois séries (min – max).

| Mesure | Jeu en cours, main | Jeu en cours, branche | Au repos, main | Au repos, branche |
| --- | --- | --- | --- | --- |
| Interface, % d'un cœur | 2,10 (1,97 – 2,13) | 0,79 (0,76 – 0,80) | 0,65 (0,61 – 0,78) | 0,64 (0,57 – 0,65) |
| Interface, réveils par minute | 6 235 (6 224 – 6 239) | 4 008 (3 984 – 4 016) | 4 080 (3 799 – 4 106) | 4 092 (3 797 – 4 191) |
| dont fil principal | 4 182 (4 174 – 4 187) | 3 794 (3 791 – 3 794) | 3 758 (3 755 – 3 758) | 3 757 (3 754 – 3 757) |
| Xvfb, % d'un cœur | 0,25 (0,23 – 0,26) | 0,03 (0,02 – 0,03) | 0,01 | 0,01 (0,00 – 0,01) |
| Xvfb, réveils par minute | 311 (269 – 352) | 44 (42 – 61) | 13 (13 – 16) | 15 (13 – 24) |

Avec un jeu en cours, l'interface consomme 2,7 fois moins (−62 %), et ses fils de rendu se réveillent dix fois moins souvent (de 2 050 à 210 réveils par minute hors fil principal). Au repos, rien ne change, comme prévu. Le reste, environ 0,6 % d'un cœur et 3 750 réveils par minute du fil principal, est la boucle de GPUI décrite plus haut. Il ne bougera pas sans changer GPUI.

Le rendu logiciel grossit le coût de chaque image. Sur un vrai processeur graphique, un redessin coûte moins de temps CPU, mais la mise en page de tout l'écran reste à faire à chaque fois : le gain relatif sera plus petit, et les redessins évités restent évités. Windows et macOS ne sont pas mesurés. Le minuteur du flux est le même sur les trois systèmes, mais la boucle de rafraîchissement de chaque système est différente.

## Écritures de l'agent et onglets cachés

Passage du 2026-12-25. L'agent annonce chacune de ses écritures (`data_changed`) : une par minute de jeu, une par correction, une par jaquette arrivée. Tous les écrans relisaient alors la base sur le fil de l'interface, même cachés. Une seule de ces lectures coûte cher, celle de toute la bibliothèque par l'onglet Jeux ; les autres prennent moins de 0,5 ms chacune, sauf la fiche affichée.

L'onglet Jeux ne relit donc plus la base tant qu'il est caché. À son ouverture, il la relit si les données ont changé depuis. Il ne la lit plus non plus au lancement de l'app, qui s'ouvre sur l'accueil.

Une écriture vue depuis l'accueil, historique synthétique de six sessions par jour (Windows 11, release, plateforme de test de GPUI, trois séries avant et après entrelacées, médianes de 21 mesures) :

| Bibliothèque | Avant | Après |
| --- | --- | --- |
| 50 jeux, 5 ans | 2,7 ms | 0,7 à 0,8 ms |
| 300 jeux, 5 ans | 2,9 à 3,0 ms | 0,8 ms |
| 1 000 jeux, 10 ans | 5,5 ms | 0,8 ms |

En échange, ouvrir l'onglet Jeux après une écriture coûte cette lecture (2 à 5 ms sur ce banc) à ce moment-là. L'onglet affiché relit à chaque écriture, comme avant.

`cargo test --release -p tdj-ui --lib screens::games::tests::bench -- --ignored --nocapture` donne ces chiffres, accueil et onglet Jeux ; le banc range les sessions jeu par jeu, alors qu'une vraie base les écrit dans l'ordre du temps ; `the_library_is_read_when_the_tab_shows` garde le comportement.

## Ce qui reste

- **Boucle de rafraîchissement de GPUI sous X11** : 60 tours par seconde fenêtre visible, même sans rien à dessiner. Elle se règle dans GPUI, pas dans l'app. À revoir si une version de GPUI l'arrête quand la fenêtre n'a rien à dessiner, et à mesurer sous Wayland, Windows et macOS.
- **Survol et animations** : non mesurés ici. Ils ne durent que le temps d'une interaction.
