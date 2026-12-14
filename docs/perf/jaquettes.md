# Jaquettes

Passage performance du 2026-12-14 (#117). Secteur : ce que coûtent les jaquettes une fois enregistrées, en mémoire de l'interface et sur le disque. Les requêtes réseau (SC-008) ne changent pas : une jaquette obtenue n'est jamais redemandée.

## Ce qui limitait

Le relais sert les jaquettes des boutiques en 600 × 900. L'agent les enregistrait telles quelles. Or la plus grande jaquette affichée fait 96 px de large (fiche d'un jeu) ; les autres 28 à 48 px.

L'interface (GPUI) décode chaque image entière en BGRA (`decode_static_image`, 4 octets par pixel, soit 2,2 Mo pour 600 × 900) et la garde tant qu'elle tourne, sans jamais l'évincer. Mesurée, une jaquette d'origine coûte même environ 9 Mo à l'interface (voir plus bas) : le rendu en garde d'autres copies. La réduction au dessin, sans mipmaps, rend en plus les petites vignettes granuleuses.

## Bancs

Deux bancs, sur 16 images photographiques recadrées en 600 × 900 (13 JPEG de qualité 90, 2 PNG, 1 WebP, 2,6 Mo en tout), comme les jaquettes des boutiques. Les images ne sont pas dans le dépôt : n'importe quel dossier d'images convient. Celles-ci viennent des données d'exemple de scikit-image.

- `TDJ_BENCH_COVERS=<dossier> cargo test --release -p tdj-agent --lib bench_covers -- --ignored --nocapture` (`crates/agent/src/covers/shrink/tests.rs`) : taille sur le disque, octets décodés comme le fait l'interface, temps de décodage et de réduction ; médiane de 5 exécutions par image.
- `scripts/bench-covers-ui.sh <binaire> <dossier> orig|small|none` : mémoire résidente de la vraie interface sous Xvfb, onglet Jeux ouvert, une jaquette par image ; `none` donne le plancher sans jaquette.

Conditions : conteneur Linux 6.18, 4 cœurs Xeon à 2,3 GHz, build release, rendu logiciel (llvmpipe) sous Xvfb, sans autre charge.

## Changement

L'agent réduit chaque jaquette à 192 px de large (deux fois la plus grande affichée, pour les écrans à haute densité), filtre Lanczos 3, dans son format d'origine : JPEG de qualité 85, PNG, ou WebP sans perte (le seul encodeur WebP disponible). La transparence est gardée. Une image plus étroite, ou qui ne se décode pas, est gardée telle quelle.

- Une jaquette qui arrive est réduite sur le fil de la requête, pas sur celui du suivi : 12 ms par jaquette en médiane, une seule fois.
- Les jaquettes déjà enregistrées par une version d'avant sont réduites au démarrage de l'agent, sur un fil à part, sous le même nom. Seul l'en-tête d'une jaquette déjà réduite est lu : ce passage ne coûte presque rien aux démarrages suivants.

## Résultats

Interface, mémoire résidente, 3 exécutions (les écarts restent sous 3 Mo) :

| | Mémoire résidente | Due aux jaquettes |
| --- | --- | --- |
| sans jaquette (plancher) | 204,6 – 205,0 Mo | — |
| jaquettes d'origine | 349,4 – 352,1 Mo | 145 Mo |
| jaquettes réduites | 216,7 – 217,9 Mo | 12 Mo (÷12) |

Banc des 16 images, 3 exécutions identiques au dixième près :

| | Avant | Après |
| --- | --- | --- |
| disque | 2 567 488 o | 451 763 o (÷5,7) |
| octets décodés par l'interface | 34 560 000 o | 3 538 944 o (÷9,8) |
| temps de décodage (somme des médianes) | 49,3 – 53,9 ms | 5,6 – 5,9 ms (÷9) |

Garde-fou par comptage (`a_shop_cover_is_shrunk_to_the_kept_width_in_its_format`) : une jaquette de 600 × 900 sort en 192 × 288, l'interface en décode au moins neuf fois moins d'octets, et le fichier fait moins d'un tiers de l'original.

## Ce qui reste

Le popover, qui est un nouveau processus à chaque ouverture, redécode ses jaquettes à chaque fois. Elles sont maintenant dix fois plus petites ; le mesurer n'aurait de sens qu'avec le popover sur un vrai bureau.
