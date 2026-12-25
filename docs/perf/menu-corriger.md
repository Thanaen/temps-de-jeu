# Menu Corriger et « Fusionner avec… »

Passage performance du 2026-12-25. Secteur : ce que coûtent, sur le fil de l'interface, l'ouverture du menu Corriger d'une fiche et chaque image de « Fusionner avec… » quand la bibliothèque est grande.

## Banc

```sh
cargo test --release -p tdj-ui --lib screens::game::tests::bench::bench_correct_menu -- --ignored --nocapture
```

La fenêtre de l'app sur la plateforme de test de GPUI, une bibliothèque de 1 000 jeux et 20 sessions par jeu (`TDJ_BENCH_GAMES`), 30 mesures (`TDJ_BENCH_FRAMES`). Comme pour [fiche-longue.md](fiche-longue.md), rien n'est envoyé au GPU : c'est le travail du processeur, pas le temps d'affichage complet.

## Ce qui limitait

- Ouvrir le menu lisait toute la bibliothèque, sessions agrégées, pour savoir s'il existe un autre jeu avec qui fusionner.
- « Fusionner avec… » construisait une ligne par jeu à chaque image, pour six lignes visibles, et recalculait deux fois la clé de recherche de chaque nom pendant une saisie.

## Changement

- `ReadStore::has_other_game` s'arrête au premier autre jeu, sans lire de session.
- La liste est celle de l'onglet Jeux (`ListArea`, `uniform_list`) : seules les lignes visibles sont dessinées, et la recherche ne se refait qu'à la frappe. Un lecteur d'écran ne voit donc, comme dans l'onglet Jeux, que les lignes proches ; la ligne choisie au clavier est dessinée après une flèche.

## Résultats

Windows 11, build release, trois séries avant et après entrelacées, sur une machine chargée par ailleurs. Médianes, en millisecondes :

| Jeux | Menu, avant | Menu, après | Une flèche, avant | Une flèche, après |
| --- | --- | --- | --- | --- |
| 30 | 0,61 à 0,71 | 0,37 à 0,49 | 0,65 à 0,67 | 0,47 à 0,55 |
| 300 | 1,70 à 1,78 | 0,35 à 0,38 | 3,71 à 4,69 | 0,47 à 0,54 |
| 1 000 | 4,47 à 4,74 | 0,34 à 0,41 | 12,6 à 21,3 | 0,49 à 0,60 |

Le coût ne dépend plus du nombre de jeux. À 1 000 jeux, une flèche ou une lettre prenait à elle seule le budget d'une image à 60 images par seconde (16,7 ms).

Garde-fou par comptage : `the_merge_picker_draws_only_the_rows_in_view`.
