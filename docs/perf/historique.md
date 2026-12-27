# Onglet Historique

Passage performance du 2026-12-27 (#219). Secteur : le coût d'une image de l'onglet Historique selon le nombre de jeux joués dans l'année. Les lectures de la base sont déjà mesurées ([agregats.md](agregats.md), L20 et L21) : un mois se lit en 75 à 260 µs, une année en 1,9 à 3,7 ms. Restait le dessin. La vue Mois et la vue Semaine montrent le calendrier ou les barres, puis les sessions du jour choisi : leur taille suit ce jour, pas la bibliothèque. La vue Année liste les jeux les plus joués : cinq, puis tous une fois la liste dépliée, sans liste virtuelle. L'accueil se sert de la même liste (`rank_list`, `crates/ui/src/rank.rs`), mais pour les seuls jeux de la semaine.

## Banc

Un test ignoré de tdj-ui, sur la plateforme de test de GPUI, comme les écrans de programmes ([non-reconnus.md](non-reconnus.md)) :

```sh
TDJ_BENCH_GAMES=300 cargo test --release -p tdj-ui --lib bench_history -- --ignored --nocapture
```

`bench_history` (dans `screens/history/tests.rs`) crée `TDJ_BENCH_GAMES` jeux. Chacun est joué une fois, un jour par jeu en remontant depuis aujourd'hui (le 5 décembre 2026) jusqu'au 1er janvier : au-delà de 339 jeux, plusieurs jeux partagent un jour. Le mois en cours et le jour choisi ont donc des sessions. Le banc ouvre l'Historique sur le mois et chronomètre 30 images complètes. Il passe à l'année, vérifie que tous les jeux y sont et chronomètre 30 images. Puis il déplie la liste et en chronomètre 30 autres. Il rend la médiane, le minimum et le maximum de chaque série.

En release, GPUI ne garde pas les sélecteurs de débogage (`debug_selector`) : le banc ne peut pas cliquer sur le bouton par son nom et déplie la liste comme le fait le bouton. Un comptage sous callgrind confirme que chaque image dépliée construit toutes les lignes (`rank_row` appelée 300 fois par image avec 300 jeux).

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge. Deux séries par taille.

La plateforme de test de GPUI ne met pas le texte en forme (`NoopTextSystem`) et n'envoie rien au GPU. Le banc n'enregistre pas non plus de jaquette : chaque ligne ne dessine que les initiales du jeu, alors qu'un jeu qui a une jaquette ajoute un élément image à sa ligne (`Covers::visual`, `crates/ui/src/cover.rs`). Les durées comptent donc le travail de l'app et de GPUI sur le processeur, sans le texte, le GPU ni les jaquettes : sur une vraie machine, une image coûte plus.

## Résultats

Médianes des deux séries, en millisecondes (minimum et maximum de la série la plus lente entre parenthèses).

| Jeux joués dans l'année | Mois | Année repliée | Année dépliée |
| --- | --- | --- | --- |
| 10 | 0,32 – 0,36 (0,32 – 0,44) | 0,37 – 0,40 (0,35 – 0,46) | 0,53 – 0,56 (0,46 – 0,69) |
| 50 | 0,38 – 0,42 (0,38 – 0,53) | 0,42 – 0,47 (0,42 – 0,65) | 1,77 – 1,91 (1,74 – 2,13) |
| 100 | 0,39 – 0,40 (0,36 – 0,46) | 0,49 (0,44 – 0,58) | 3,33 – 3,35 (3,01 – 6,37) |
| 300 | 0,37 – 0,38 (0,35 – 0,56) | 0,63 – 0,67 (0,60 – 0,91) | 8,83 – 9,08 (8,50 – 9,59) |
| 500 | 0,44 (0,37 – 0,91) | 0,66 – 0,73 (0,63 – 0,84) | 15,5 – 15,7 (14,8 – 17,3) |
| 1 000 | 0,43 – 0,48 (0,43 – 0,65) | 0,86 – 0,88 (0,83 – 1,09) | 33,3 – 34,0 (31,9 – 35,8) |

Le mois reste sous une demi-milliseconde. L'année repliée ne dessine que cinq jeux : elle croît à peine. L'année dépliée coûte environ 30 µs par jeu jusqu'à 500, un peu plus au-delà.

## Ce qui limite

callgrind sur le banc avec 300 jeux (10 images par série), rapporté au dessin de la fenêtre (`Window::draw`) :

- 24 % dans `History::render`, dont 18 points dans les lignes de la liste (`rank_row`). Les deux tiers de ces 18 points vont à la durée de chaque jeu (`duration` : texte lu par Fluent, chiffres et unités) et au texte que lit un lecteur d'écran (`spoken`) ;
- le reste dans GPUI : construction de la mise en page (environ 23 %), `prepaint` (28 %, calcul de la mise en page compris) et `paint` (24 %) des éléments de chaque ligne.

Comme pour les autres écrans, le temps est surtout dans le dessin de GPUI, proportionnel au nombre d'éléments. Garder les textes des lignes d'une image à l'autre retirerait au plus 12 % d'une image, et plutôt 8 % : une partie de `duration` construit des éléments, qu'il faudrait refaire de toute façon. C'est sous le seuil de 20 % de la méthode.

## Décision

Aucun changement de code.

- Le mois et l'année repliée, les vues de tous les jours, restent sous 1 ms quelle que soit la bibliothèque.
- Dépliée, l'année tient dans le budget de 16 ms d'une image à 60 Hz jusqu'à 500 jeux joués dans l'année, sans compter le texte, le GPU ni les jaquettes ; avec eux, la limite réelle est plus basse. L'écran se redessine à chaque pas de défilement, à chaque message de l'agent pendant une partie, au changement de minute et au survol : au-delà de 500 jeux, un défilement perdrait des images.
- Jouer plusieurs centaines de jeux différents en un an est rare ; à 50 jeux, l'image dépliée prend moins de 2 ms.
- Comme pour les écrans de programmes, seule une liste virtuelle rendrait le coût indépendant de la longueur de la liste. La colonne de droite a déjà un en-tête fixe et seules ses lignes défilent (`ScrollArea::render_rows`), mais `rank_list` y entre comme une seule ligne : il faudrait d'abord en faire une ligne par jeu.

## Ce qui reste

- Si un retour montre une année dépliée lente, le levier est `ListArea` (`crates/ui/src/scroll.rs`), qui enveloppe déjà `uniform_list`, avec une ligne par jeu. L'accueil, qui partage `rank_list`, n'en a pas besoin : il ne liste que les jeux de la semaine.
- Aucune vraie plateforme n'a été mesurée, Linux compris : sous Windows, macOS ou un vrai serveur graphique Linux, les durées absolues seront plus grandes, pas leur proportion au nombre de lignes.
