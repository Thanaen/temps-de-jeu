# Relecture des catalogues de Heroic et de Lutris

Passage performance du 2026-12-29 (#231). Secteur : ce que coûte la relecture des catalogues des launchers sous Linux, hors Steam (déjà mesuré dans [import-temps.md](import-temps.md) : 7 à 11 ms pour 300 jeux installés). L'agent relit les catalogues toutes les 15 minutes, et une minute après l'arrivée d'un programme qu'un catalogue pourrait déclarer (`Recognizer::refresh_if_due`, `crates/agent/src/recognize.rs`). Heroic se lit aussi pour chercher la jaquette locale d'un jeu (`Heroic::cover`), une fois par jeu.

## Banc

`cargo run --release -p tdj-launchers --example bench-catalogues -- [exécutions] [jeux en bibliothèque] [installés] [Kio par jeu]` (`crates/launchers/examples/bench-catalogues.rs`).

Le banc fabrique un dossier de Heroic : des bibliothèques Epic (`store_cache/legendary_library.json`) et GOG (`store_cache/gog_library.json`) de `jeux en bibliothèque` jeux chacune, dont `installés` sont installés (`legendaryConfig/legendary/installed.json`, `gog_store/installed.json`). Chaque jeu de bibliothèque porte les champs qu'y écrit Heroic, et sa page de boutique (`extra` : description, configuration requise, genres), d'environ `Kio par jeu`. Le dossier de Lutris a `installés` jeux dans `pga.db`, chacun avec son fichier de configuration. Le banc chronomètre `installed_games` de Heroic et de Lutris, et la jaquette du dernier jeu GOG, qui se cherche dans les deux bibliothèques. Il donne la médiane et les extrêmes, et le pic de mémoire allouée pendant un appel (`testing::CountingAllocator`, un allocateur qui compte). Il ne compte que pendant un premier appel, mis à part : les appels chronométrés ne paient qu'une lecture de plus par allocation. Le pic est une borne haute : un bloc agrandi compte l'ancienne et la nouvelle taille, même quand il grandit sur place.

La taille d'une page de boutique est une hypothèse : le banc n'a pas été comparé à un vrai dossier de Heroic. Trois tailles sont mesurées : 50 jeux et 1 Kio par jeu, 400 et 2 Kio, 2 000 et 4 Kio (19 Mio de bibliothèques, une grande collection de jeux gratuits d'Epic).

Conditions : conteneur Linux, 4 cœurs, build release, sans autre charge, fichiers dans le cache de pages. Deux séries de 21 exécutions par taille ; les versions alternent : avant, après, avant, après.

## Ce qui limitait

Lutris ne coûte presque rien : 0,1 à 1,1 ms pour 5 à 100 jeux installés, une requête SQLite et un fichier YAML par jeu.

Heroic nomme ses jeux GOG installés par `store_cache/gog_library.json`. Ce fichier liste tous les jeux possédés, installés ou non, avec leur page de boutique. Il était construit en entier en mémoire (`serde_json::Value`), puis réduit aux noms : pour 400 jeux et un fichier de 1,1 Mio, 4,2 Mio alloués et 2,4 ms à chaque relecture ; pour 2 000 jeux et 9,7 Mio, 29 Mio et 16 à 18 ms. Une `Value` prend plusieurs fois la taille du texte : une table par objet, une chaîne par texte. Le garde-fou, dont les pages ont plus de petits objets, en mesure quinze fois la taille. Avec la grande bibliothèque, l'agent, qui tient en 17 à 20 Mo ([memoire-agent.md](memoire-agent.md)), approchait le temps d'un appel le budget de 50 Mo de SC-006. La recherche d'une jaquette lisait les trois bibliothèques de la même façon : 4,4 ms et 28 à 32 ms.

## Changement

Les bibliothèques se lisent sans construire ce qui ne sert pas (`crates/launchers/src/heroic/library.rs`). Pour chaque jeu, l'analyse ne garde que `app_name`, `title` et `art_square`, et passe sur le reste sans l'allouer (`IgnoredAny` de serde). Elle reste aussi tolérante qu'avant : une entrée qui n'est pas un objet est sautée sans cacher les autres, un champ d'un autre type que texte se lit comme absent, et un fichier abîmé ne donne aucun nom. Deux écarts. Une clé voulue en double dans une entrée, que `JSON.stringify` n'écrit pas, rend maintenant le fichier illisible, au lieu de garder la dernière valeur. Et quand une bibliothèque liste deux fois le même jeu, et que sa première entrée a une jaquette d'un autre type que texte, la seconde n'est plus lue : le jeu n'a pas de jaquette de cette bibliothèque. Un tel fichier peut s'écrire, mais Heroic ne liste un jeu qu'une fois et écrit ses jaquettes en texte : l'écart est assumé. Un écart dans l'autre sens, voulu : ce qui est sauté n'est que survolé, donc une page de boutique mal formée (une description coupée au milieu d'un emoji, que `JSON.stringify` écrit telle quelle) ne cache plus toute la bibliothèque. Sans jeu GOG installé, la bibliothèque GOG n'est plus lue.

Le fichier est lu d'un bloc. Au fil d'un `io::Read` (`serde_json::from_reader`), le pic tombait à 0,3 Mio pour la grande bibliothèque, mais l'analyse devenait cinq fois plus lente : 22 ms au lieu de 4,5 (mesuré avec l'ancien allocateur du banc, qui comptait à chaque appel). La taille du fichier en mémoire, le temps d'un appel, est le prix retenu.

| Bibliothèques | Mesure | Avant | Après |
| --- | --- | --- | --- |
| 50 jeux, 1 Kio par jeu | jeux installés | 0,29 – 0,30 ms, 0,4 Mio | 0,10 – 0,11 ms, 0,1 Mio |
| | une jaquette | 0,52 – 0,64 ms | 0,14 ms |
| 400 jeux, 2 Kio par jeu | jeux installés | 2,38 – 2,39 ms, 4,2 Mio | 0,73 – 0,75 ms, 1,2 Mio |
| | une jaquette | 4,35 – 4,46 ms | 1,26 – 1,34 ms |
| 2 000 jeux, 4 Kio par jeu | jeux installés | 16,5 – 17,9 ms, 29,0 Mio | 4,55 – 4,72 ms, 9,8 Mio |
| | une jaquette | 28,0 – 31,6 ms | 8,83 – 12,5 ms |

Médianes des deux séries. La relecture est 3 à 3,5 fois plus rapide, la jaquette 3 à 3,5 fois (la seconde série de la grande bibliothèque est plus bruitée), le pic de mémoire 3 fois plus bas : il ne reste que le fichier lu. L'objectif de ×10 n'est pas atteint sur le temps : ce qui reste est la lecture du fichier et son survol, que seule une lecture au fil, cinq fois plus lente, réduirait encore.

En temps, le gain est petit à l'échelle de l'heure : quatre relectures par heure de la bibliothèque de 400 jeux coûtaient 10 ms, elles en coûtent 3. Le pic de mémoire est ce qui compte : il passait de 29 à 10 Mio pour la grande bibliothèque.

## Garde-fous

- `the_library_is_read_without_keeping_its_store_pages` (`crates/launchers/tests/heroic_memory.rs`, seul dans son programme pour que l'allocateur qui compte ne mesure que lui) : relire les jeux installés alloue moins d'une fois et demie la taille d'une bibliothèque d'environ 1 Mio. L'ancien code en allouait quinze fois la taille.
- `a_strange_library_entry_does_not_hide_the_others` et `a_library_may_list_its_games_by_name` (`crates/launchers/tests/heroic.rs`) : entrées qui ne sont pas des objets, noms d'un autre type, champ `extra` qui contient un `title`, liste en objet, fichier abîmé. Ils passent sur l'ancien code et sur le nouveau.
- `a_broken_store_page_does_not_hide_the_names` : une moitié d'emoji dans une description ne cache plus le nom. Il échoue sur l'ancien code.
- Les tests existants de Heroic (jeux rendus, temps, jaquettes) passent sans changer leurs assertions.

## Pistes

- Le pic restant est la taille du fichier. Une lecture au fil le supprimerait au prix de cinq fois plus de temps ; à refaire si une vraie bibliothèque s'avère bien plus grosse que 10 Mio.
- Windows et macOS lisent Heroic de la même façon ; les catalogues propres à Windows (Epic, GOG Galaxy, registre) restent à mesurer sur matériel.
