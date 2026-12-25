# Fiche d'un jeu dépliée sur un long historique

Passage performance du 2026-12-22 (#181). Secteur : le coût d'une image de la fiche d'un jeu quand sa liste de sessions est dépliée.

La fiche montre d'abord 5 sessions. Chaque clic sur « 50 sessions de plus » en ajoute 50 ; quand il en reste 50 ou moins, le bouton devient « Les 1 000 sessions » et montre le reste. Chaque session affichée est une ligne dessinée à chaque image. Elle fait partie de la page, qui défile d'un bloc, et n'est pas dans une liste qui ne dessine que les lignes visibles comme celle de l'onglet Jeux (`ListArea`, `uniform_list`).

La fenêtre est redessinée à chaque cran de molette, à chaque changement de minute pendant une partie et à chaque message de l'agent. Elle l'est aussi quand le pointeur passe d'une ligne à l'autre, car le « … » de chaque ligne a un état de survol et une infobulle.

## Banc

```sh
cargo test --release -p tdj-ui --lib screens::game::tests::bench -- --ignored --nocapture
```

Le code est dans `crates/ui/src/screens/game/tests/bench.rs`. Le banc ouvre la vraie fenêtre de l'app sur la plateforme de test de GPUI (`screens::testing::Fixture`) :

- la base contient un jeu et 1 000 sessions closes, une par jour (`TDJ_BENCH_SESSIONS`) ;
- le banc presse le vrai bouton de la liste 0, 1, 5 puis 20 fois. Il s'arrête dès que toutes les sessions sont affichées, car un clic de plus replierait la liste : avec 955 sessions ou moins, le dernier palier mesuré compte donc moins de 20 clics ;
- à chaque palier, il chronomètre 30 images complètes (`TDJ_BENCH_FRAMES`) : `window.refresh()` puis `run_until_parked`, c'est-à-dire rendu des vues, mise en page, prépeinture et peinture ;
- il donne la médiane, le minimum et le maximum de chaque palier.

La plateforme de test ne façonne pas le texte comme les vraies plateformes et n'envoie rien au GPU. Le banc mesure donc ce que l'app et GPUI font sur le processeur, pas le temps d'affichage complet. Le coût réel par ligne sous Windows et macOS reste à mesurer sur matériel.

Conditions de mesure :

- machine : conteneur Linux, 4 cœurs Xeon à 2,3 GHz ;
- build release, cinq exécutions du banc ;
- le conteneur est bruyant : d'une série d'exécutions à l'autre, les médianes ont varié jusqu’à 40 % sans changement de code.

## Résultats

| Clics | Sessions affichées | Médianes des 5 exécutions (ms) | Extrêmes (ms) |
| --- | --- | --- | --- |
| 0 | 5 | 0,52 à 0,53 | 0,44 – 0,79 |
| 1 | 55 | 2,16 à 2,36 | 2,08 – 2,55 |
| 5 | 255 | 8,45 à 9,16 | 8,09 – 9,92 |
| 20 | 1 000 | 41,2 à 45,8 | 38,4 – 53,0 |

Le coût croît avec le nombre de lignes : environ 33 µs par session affichée jusqu'à 255, de 40 à 45 µs à 1 000, au-dessus d'un socle d'environ 0,5 ms pour le reste de la fiche. À 60 images par seconde, une image dispose de 16,7 ms. Le banc dépasse ce budget entre 380 et 500 sessions affichées environ, soit de 8 à 10 clics.

## Ce qui limite

Profil callgrind d'une exécution complète du banc : les quatre paliers, chacun avec 32 images (celle du changement, celle de chauffe, puis les 30 mesurées), plus l'image de chaque clic intermédiaire (3 entre 1 et 5 clics, 14 entre 5 et 20) et deux de plus au premier clic (prise du focus du bouton, passage au clavier), soit 147 images de la fiche, auxquelles s'ajoutent 3 images de l'onglet Jeux à l'ouverture : 150 en tout. Les pourcentages qui suivent sont des parts des instructions de toute l'exécution, remplissage de la base compris. Un compte d'instructions n'est pas un temps : il indique la répartition, pas un gain.

- `Window::draw`, le dessin des images, fait 92 % des instructions.
- `GameSheet::render`, le code de l'app qui construit les éléments de la fiche, en fait 33 %. Ses deux grandes parties :
  - `session_row`, 23 %. Une ligne coûte surtout par ses textes, recalculés à chaque image :
    - le jour : `session_day`, 5,5 % ;
    - le jour lu par un lecteur d'écran : `session_day_spoken`, 4,3 % ;
    - la durée : `duration`, 4,7 %, éléments compris ;
    - la durée lue : `duration_spoken`, 2,2 % ;
    - le modèle de l'étiquette : `template`, 1,8 % ;
    - les heures : `format`, 1,4 %.
  - le bouton « … » de chaque ligne : `session_more`, 7 %.
- GPUI fait le reste du dessin, environ 59 % : prépeinture, peinture, calcul des styles, allocations, et la mise en page Taffy (environ 13 %).

En tout, les textes des lignes font environ 20 % des instructions, soit environ 22 % de celles du dessin.

Aucune requête à la base n'a lieu pendant ces images. La fiche lit le jeu une fois (`game_detail`, mesuré dans [agregats.md](agregats.md)), puis à chaque changement des données.

## Décision

Aucun changement de code.

- **Garder les textes des lignes d'une image à l'autre.** Un prototype non gardé a mis le jour, les heures et l'étiquette lue de chaque ligne en cache, par session, jour courant et durée. Mesuré de la même façon, l'image a baissé d'environ 10 % à 255 sessions et de 20 à 25 % à 1 000. Ces écarts sont du même ordre que la dispersion d'une série à l'autre. À 1 000 sessions, l'image resterait au-dessus du budget, et en usage courant elle tient déjà dans quelques millisecondes. Le cache ajouterait un état à invalider à chaque changement des données, du jour et de la langue. Le gain ne paie pas ce coût.
- **Ne dessiner que les lignes visibles.** C'est le seul levier qui viserait ×10 au-delà de quelques centaines de sessions. Une zone de défilement propre à la liste ne suffit pas : celle de l'Historique (#111) dessine encore toutes ses lignes (`ScrollArea`). Il faudrait une liste dessinée par fenêtre visible, comme `ListArea` dans Jeux, ou une fenêtre glissante avec des espaces vides en haut et en bas dans la page. Le parcours au clavier et l'annonce aux lecteurs d'écran devraient alors suivre des lignes qui ne sont pas toutes dessinées. C'est un changement de design, à faire seulement si quelqu'un déplie régulièrement plusieurs centaines de sessions.

En usage courant, une image coûte de 0,5 ms (5 sessions) à 2,4 ms (55 sessions) sur le banc, et environ 4 ms à 105 sessions d'après la pente mesurée.
