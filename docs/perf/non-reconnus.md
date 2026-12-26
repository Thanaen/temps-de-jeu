# Écrans des programmes non reconnus et écartés

Passage performance du 2026-12-26 (#212). Secteur : les deux écrans qui listent des programmes, « Programmes non reconnus » (depuis l'onglet Jeux) et « Programmes écartés » (depuis les Réglages), quand la liste est longue. Contrairement à l'onglet Jeux et à « Fusionner avec… » ([menu-corriger.md](menu-corriger.md)), ils construisent, mettent en page et peignent toutes leurs lignes à chaque image, même celles hors de la fenêtre. Les programmes écartés s'accumulent avec le temps : chaque « Ce n'est pas un jeu » en ajoute au moins un, et plusieurs quand il vise un jeu qui regroupe plusieurs programmes.

## Banc

Deux tests ignorés de tdj-ui, sur la plateforme de test de GPUI, comme la fiche d'un jeu ([fiche-longue.md](fiche-longue.md)) :

```sh
TDJ_BENCH_PROGRAMS=100 cargo test --release -p tdj-ui --lib bench_unrecognized -- --ignored --nocapture
TDJ_BENCH_PROGRAMS=100 cargo test --release -p tdj-ui --lib bench_dismissed -- --ignored --nocapture
```

`bench_unrecognized` (dans `screens/programs/unrecognized/tests.rs`) crée `TDJ_BENCH_PROGRAMS` programmes non reconnus, vus deux fois chacun. `bench_dismissed` (dans `screens/programs/dismissed/tests.rs`) crée autant de programmes écartés pour de bon. Chacun ouvre son écran, vérifie que toutes les lignes y sont, puis chronomètre 30 images complètes (`redraw` : `window.refresh()` puis exécution jusqu'au repos, qui redessine la fenêtre). Il rend la médiane, le minimum et le maximum.

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge. Deux séries par taille.

La plateforme de test de GPUI ne met pas le texte en forme (`NoopTextSystem`) et n'envoie rien au GPU. Les durées comptent donc le travail de l'app et de GPUI sur le processeur, sans le texte ni le GPU : sur une vraie machine, une image coûte plus.

## Résultats

Médianes des deux séries, en millisecondes (minimum et maximum de la série la plus lente entre parenthèses).

| Programmes | Non reconnus | Écartés |
| --- | --- | --- |
| 10 | 0,56 – 0,81 (0,66 – 1,03) | 0,33 – 0,33 (0,28 – 0,42) |
| 50 | 2,15 – 2,17 (2,08 – 2,43) | 1,20 – 1,24 (1,18 – 1,29) |
| 100 | 4,05 – 4,23 (4,09 – 4,41) | 2,54 – 2,60 (2,46 – 2,88) |
| 200 | 8,01 – 8,21 (7,63 – 9,29) | 4,71 – 4,78 (4,22 – 5,57) |
| 500 | 21,8 – 22,7 (20,8 – 23,9) | 11,3 – 11,9 (10,9 – 12,9) |

Le coût croît comme le nombre de lignes : environ 40 µs par programme non reconnu (un nom, une ligne de détail, deux boutons) et 23 µs par programme écarté (un nom, un bouton).

## Ce qui limite

callgrind sur l'écran des non reconnus avec 200 programmes, rapporté au dessin de la fenêtre (`Window::draw`), sur la première image comme sur les suivantes :

- 23 % dans `Unrecognized::render`, qui construit les lignes (`row`). La mise en forme des textes par Fluent (`I18n::program_seen`, la durée observée) en fait 5 points ;
- le reste dans GPUI : mise en page (environ 22 %), `prepaint` (16 %) et `paint` (29 %) des éléments de chaque ligne.

Comme pour la fiche d'un jeu, le temps est surtout dans le dessin de GPUI, et il est proportionnel au nombre d'éléments. Mettre les lignes en cache ne retirerait qu'une partie des 23 % du rendu de l'app, sous le seuil de 20 % de la méthode.

## Décision

Aucun changement de code.

- Ces écrans se redessinent à chaque pas de défilement (molette ou pavé tactile, donc à la cadence de l'écran pendant un défilement), à chaque message de l'agent (toutes les 10 s pendant une session, voir [interface-ouverte.md](interface-ouverte.md)), au changement de minute et au survol. Chaque image coûte le nombre de lignes multiplié par 23 à 40 µs.
- Jusqu'à 200 programmes, une image tient sous 9 ms, dans le budget de 16 ms d'une image à 60 Hz, sans compter le texte ni le GPU. À 500, elle prend 22 ms pour les non reconnus : un défilement y perdrait des images.
- Ces listes restent courtes en usage normal. Un programme n'est proposé que si l'heuristique le prend pour un jeu possible (`research.md`, R8), et chaque décision le retire de la liste des non reconnus. Les écartés grandissent à chaque « Ce n'est pas un jeu », un geste rare.
- Seule une liste virtuelle (`uniform_list`, comme l'onglet Jeux) rendrait le coût indépendant de la longueur de la liste. Une ligne fait 72 px pour un programme non reconnu et 65 px pour un programme écarté (`ROW_NAME_ONLY`), et la fenêtre 760 px par défaut : moins de dix lignes sont visibles. Une liste virtuelle dessinerait donc à peu près ce que mesure la ligne « 10 » du tableau, soit un gain de l'ordre de ×30 à 500 programmes (×27 à ×40 pour les non reconnus, ×35 pour les écartés ; estimation tirée du tableau, pas d'un prototype). Il ne se verrait qu'au-delà de 200 programmes, et un lecteur d'écran ne verrait plus que les lignes proches.

## Ce qui reste

- Si une liste dépasse un jour quelques centaines de programmes, passer à `uniform_list` est le levier. L'écran des écartés est le plus simple à changer : son en-tête est déjà fixe et seules ses lignes défilent (`ScrollArea::render_rows`). Celui des non reconnus défile en entier (`page`, `crates/ui/src/screens/programs.rs`) : il faudrait d'abord sortir sa liste du défilement de la page, comme l'onglet Jeux.
- Aucune vraie plateforme n'a été mesurée, Linux compris : sous Windows, macOS ou un vrai serveur graphique Linux, les durées absolues seront plus grandes, pas leur proportion au nombre de lignes.
