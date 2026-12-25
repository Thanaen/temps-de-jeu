# Jaquettes

Passage performance du 2026-12-14 (#117). Secteur : ce que coûtent les jaquettes une fois enregistrées, en mémoire de l'interface et sur le disque. Les requêtes réseau (SC-008) ne changent pas : une jaquette obtenue n'est jamais redemandée.

## Ce qui limitait

Le relais sert les jaquettes des boutiques en 600 × 900. L'agent les enregistrait telles quelles. Or la plus grande jaquette affichée fait 96 px de large (fiche d'un jeu) ; les autres 28 à 40 px.

L'interface (GPUI) décode chaque image entière en BGRA (`decode_static_image`, 4 octets par pixel, soit 2,2 Mo pour 600 × 900) et la garde tant qu'elle tourne, sans jamais l'évincer. Elle la copie aussi dans l'atlas de textures du rendu, dont une page fait au moins 1024 × 1024 (4 Mio) : une jaquette de 600 × 900 occupe une page à elle seule, alors qu'une quinzaine de jaquettes de 192 × 288 tiennent dans une page. La réduction au dessin, sans mipmaps, rend en plus les petites vignettes granuleuses.

## Bancs

Deux bancs, sur 16 images photographiques recadrées en 600 × 900 (13 JPEG de qualité 90, 2 PNG, 1 WebP avec perte ; 2,6 Mo en tout), comme les jaquettes des boutiques. Les images ne sont pas dans le dépôt : n'importe quel dossier d'images convient. Celles-ci viennent des données d'exemple de scikit-image.

- `TDJ_BENCH_COVERS=<dossier> cargo test --release -p tdj-agent --lib covers::shrink::tests::bench -- --ignored --nocapture` (`crates/agent/src/covers/shrink/tests/bench.rs`) : taille sur le disque, octets décodés comme le fait l'interface, temps de décodage et de réduction ; médiane de 5 exécutions par image (`TDJ_BENCH_RUNS`).
- `scripts/bench-covers-ui.sh <binaire> <dossier> orig|small|none [exécutions]` : mémoire résidente de la vraie interface sous Xvfb, onglet Jeux ouvert, une jaquette par image ; `none` donne le plancher sans jaquette. Le script vérifie que les jaquettes sont bien réduites (`small`) ou intactes (`orig`) avant de mesurer.

Conditions : conteneur Linux 6.18, 4 cœurs Xeon à 2,3 GHz, build release, sans autre charge. Sous Xvfb, le rendu est logiciel (llvmpipe) : les pages de l'atlas sont dans la mémoire du processus et comptent dans sa mémoire résidente. Avec une vraie carte graphique, elles sont en mémoire vidéo : la mémoire résidente ne garde alors que les images décodées (34,6 → 3,5 Mo pour ces 16 jaquettes), dans le même rapport.

## Changement

L'agent réduit chaque jaquette à 192 px de large (`tdj_store::COVER_SAVED_WIDTH` : deux fois la plus grande affichée, pour les écrans à haute densité ; la fiche du jeu, qui montre la plus grande, vérifie à la compilation qu'elle tient dans cette largeur), filtre Lanczos 3. JPEG de qualité 85 et PNG gardent leur format. Un WebP opaque devient un JPEG : le seul encodeur WebP disponible est sans perte et ferait grossir le fichier ; un WebP transparent reste en WebP sans perte. La transparence est gardée ; un canal alpha où tout est opaque ne compte pas. Restent telles quelles : une image plus étroite, animée (elle serait figée), de plus de 8 192 px de côté, de plus de 32 Mio une fois décodée, ou illisible. Les limites du décodeur ne bornent que les côtés : la taille décodée se vérifie sur l'en-tête, avant de décoder. Le décodeur WebP réserve la mémoire sur la foi de tailles qu'il ne vérifie pas : un WebP dont un bloc dépasse la fin du fichier (4 Gio réservés pour un bloc EXIF mensonger dans un fichier de 68 octets, de quoi faire tomber l'agent), ou dont l'image est plus grande que le canevas annoncé, est refusé sur ses en-têtes. Ce refus garde aussi tel quel un WebP suivi d'octets en trop, que le décodeur aurait lu : une jaquette non réduite, rien de plus. Pendant la réduction d'une jaquette proche des 32 Mio, l'agent prend jusqu'à environ trois fois cette taille (décodeur, rotation, réduction), le temps de la réduire ; une jaquette de boutique (600 × 900, 1,6 Mio décodée) reste loin de ce cas.

- Une jaquette qui arrive est réduite sur le fil de la requête, pas sur celui du suivi : environ 15 ms par jaquette, une seule fois.
- Les jaquettes déjà enregistrées par une version d'avant sont réduites au démarrage de l'agent, sur un fil à part, sous le même nom (le format se lit dans les octets, pas dans l'extension). La décision se prend sur l'en-tête : une jaquette déjà réduite n'est pas décodée (un JPEG est tout de même lu en entier, quelques dizaines de Ko). Une interface ouverte pendant ce passage garde l'image d'avant jusqu'à sa fermeture. Le ménage du dossier laisse les fichiers temporaires de moins d'une minute, ceux d'une écriture en cours.

## Résultats

Interface, mémoire résidente sous Xvfb (llvmpipe), 3 exécutions :

| | Mémoire résidente | Due aux jaquettes |
| --- | --- | --- |
| sans jaquette (plancher) | 205,1 – 205,8 Mo | — |
| jaquettes d'origine | 346,0 – 348,3 Mo | 142 Mo |
| jaquettes réduites | 215,9 – 217,9 Mo | 11 Mo (÷13) |

Banc des 16 images, 3 exécutions (tailles identiques, temps en somme des médianes) :

| | Avant | Après |
| --- | --- | --- |
| disque | 2 567 488 o | 422 571 o (÷6,1) |
| octets décodés par l'interface | 34 560 000 o | 3 538 944 o (÷9,8) |
| temps de décodage | 56,5 – 68,6 ms | 6,0 – 7,3 ms (÷9,4) |

Garde-fou par comptage (`a_shop_cover_is_shrunk_to_the_saved_width_in_its_format`) : une jaquette de 600 × 900 sort en 192 × 288, l'interface en décode au moins neuf fois moins d'octets, et le fichier fait moins d'un tiers de l'original.

## File des demandes

Passage du 2026-12-25. Secteur : le temps qu'une bibliothèque met à recevoir ses jaquettes et ses noms officiels.

L'agent range une réponse et demande le jeu suivant à chaque sondage : toutes les 10 secondes sans jeu, toutes les 5 secondes en jeu. Une demande prend bien moins d'une seconde ; le reste était de l'attente. De même, un jeu reconnu alors que tout était à jour attendait la relecture de la base, jusqu'à 10 minutes, et son nom officiel n'arrivait dans l'état en direct (icône, accueil) qu'au point de contrôle suivant, jusqu'à 60 secondes plus tard.

Désormais, hors d'une partie (aucune session d'un jeu reconnu n'est ouverte ; un programme non reconnu ne compte pas), une réponse réveille la boucle, et le jeu suivant part une seconde après le précédent (`covers::PACE`). Rien ne change pendant une partie, ni après un échec du relais : en panne, il n'use pas en quelques minutes l'essai du jour de toute la bibliothèque. Une jaquette absente du cache de Lutris ou Heroic, elle, laisse partir le jeu suivant : rien n'est allé sur le réseau. Un sondage qui a écrit dans la base fait chercher un jeu nouveau aussitôt, et un nom arrivé est relu tout de suite.

Les jeux sont toujours servis du plus ancien au plus récent : un jeu nouveau passe après ceux qui attendent encore, par exemple pendant le premier import. Et chaque jaquette arrivée fait relire la base à l'interface : une fenêtre ouverte pendant un grand premier import la relit environ une fois par seconde, au lieu d'une fois par sondage.

| Bibliothèque importée au premier lancement | Avant (un jeu par sondage de 10 s) | Après (un jeu par seconde) |
| --- | --- | --- |
| 300 jeux | 50 min | 5 min |
| 1 000 jeux | 2 h 47 | 17 min |

Ces durées se déduisent des cadences. Vérifié sur neuf jeux et une fausse source qui répond en 300 ms : 90 s avant, 9,1 s après ; `a_whole_library_follows_from_one_poll` garde le compte : un seul sondage suffit à toute la bibliothèque, au lieu d'un par jeu, et plus aucun réveil ne suit la dernière réponse. Chercher un jeu à demander coûte 0,17 à 0,27 ms sur une base de 1 000 à 1 500 jeux, une fois par écriture du suivi (une par minute de jeu).

## Ce qui reste

- Un PNG à palette sort en couleurs pleines : son fichier peut grossir un peu, sa mémoire décodée baisse quand même dix fois.
- Seule la largeur est bornée : une image très haute et étroite resterait grande. Les jaquettes sont au format 2:3.
- Le popover, nouveau processus à chaque ouverture, redécode ses jaquettes à chaque fois ; elles sont maintenant dix fois plus petites.
