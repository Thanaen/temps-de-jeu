# Import du temps antérieur

Passage performance du 2026-12-25 (#198). Secteur : l'import du temps que les launchers connaissent déjà (FR-032). Au premier démarrage, avant de commencer le suivi, l'agent appelle `import::prior_time_once` (`crates/agent/src/import.rs`). Pour chaque launcher, il lit les jeux installés et le temps connu, puis `Store::import_prior_time` (`crates/store/src/write.rs`) rattache chaque titre à son jeu, ou en crée un, et écrit son temps, en une transaction. Steam est le cas mesuré : c'est le launcher le plus courant, et son temps vient d'un fichier qui grossit avec le compte, `userdata/<compte>/config/localconfig.vdf`.

## Banc

`cargo bench -p tdj-agent --bench prior_import -- [exécutions] [applis] [installés] [Kio de bourre]` (`crates/agent/benches/prior_import.rs`). Le banc fabrique un dossier de Steam : `loginusers.vdf`, un manifeste par jeu installé, et un `localconfig.vdf` avec une entrée par appli sous `Software/Valve/Steam/apps`, avec les clés qu'y écrit Steam. Des amis, que l'import ne lit pas, viennent avant les applis, comme dans les vrais fichiers, jusqu'à la taille demandée. Un vrai `localconfig.vdf` contient les amis, les discussions et les réglages du compte : 2 Mio est courant, et Steam le laisse grossir jusqu'à plus de 20 Mio sur un vieux compte. Le banc chronomètre séparément la lecture des manifestes, la lecture du temps, l'écriture dans une base neuve, puis l'import complet. Les deux dernières mesures appellent `prior_time_once` elle-même, la première avec ce que Steam a rendu, lu d'avance, la seconde avec Steam ; chacune vérifie ensuite que chaque jeu installé a reçu son temps.

Conditions : conteneur Linux, 4 cœurs Xeon à 2,3 GHz, build release, sans autre charge. Deux séries de 9 exécutions par version, avant et après en alternance, sur quatre dossiers :

- 900 applis, dont 300 installées, fichier de 2 Mio (le cas de référence) ;
- 3 000 applis, dont 1 000 installées, 2 Mio ;
- 900 applis, dont 300 installées, 8 Mio ;
- 100 applis, dont 30 installées, 512 Kio.

## Ce qui limitait

Deux choses, selon la taille du compte :

- **La lecture de `localconfig.vdf`.** `playtime_at` lisait tout le fichier en arbre avec `keyvalues-parser`, puis n'en gardait que `Software/Valve/Steam/apps`. Sur le fichier de 2 Mio, l'analyse prenait 90 ms, la copie de l'arbre en chaînes possédées 15 ms, le décodage UTF-8 1 ms (mesure à part, sur le même fichier). Le coût suivait la taille du fichier, pas le nombre d'applis : 10 ms à 268 Kio, 115 ms à 2 Mio, 450 ms à 8 Mio, pour les mêmes 900 applis.
- **L'écriture, avec beaucoup de jeux installés.** Pour chaque titre sans source connue, `game_for_title` relisait tous les jeux de la base (`known_games`) pour chercher son nom. Dans un import, chaque titre ajoute un jeu, et le titre suivant le relit : le coût croissait avec le carré du nombre de jeux. callgrind : 92 % des instructions de l'import dans `game_for_title`, surtout dans la lecture des lignes de SQLite et la préparation des requêtes. 30 jeux : 1,5 ms ; 300 : 30 ms ; 1 000 : 300 ms.

Le reste est la lecture des manifestes (20 à 35 µs par jeu installé).

## Changement

- **Lire seulement l'objet des applis.** `vdf::read_at` survole le texte sans arbre (`Tokens` : chaînes, accolades, commentaires), descend `Software/Valve/Steam/apps` par la première occurrence de chaque clé dans le texte, sans casse, et passe les autres objets en comptant leurs accolades. Seul l'objet trouvé est lu par `keyvalues-parser`. Le survol suppose un fichier écrit par Steam : une clé n'y a qu'une casse (sinon `get_obj` prend celle qui vient d'abord dans l'ordre des octets, et non la première du texte), et les `\` y sont échappés (un fichier retouché à la main avec des `\` seuls peut être découpé autrement). Quand le survol ne trouve pas le chemin, ou rencontre ce qu'il ne suit pas (`#include`, condition `[$WIN32]`, fin abrupte), ou que l'objet trouvé ne se lit pas, tout le fichier est lu comme avant.
- **Lire les jeux connus une fois par import.** `KnownGames` garde les jeux lus au premier titre qui en a besoin, et y ajoute les jeux et les sources que l'import crée. Les titres suivants cherchent leur nom dans cette liste, qui est celle que la base rendrait : même ordre, mêmes sources. Les trois requêtes du rattachement sont préparées une fois (`prepare_cached`).

Les sorties ne changent pas pour un fichier que Steam a écrit : les tests existants de Steam et de l'import passent sans modification, sauf le test unitaire de `playtimes`, qui reçoit désormais l'objet des applis au lieu du fichier entier. Un seul cas change : un `localconfig.vdf` abîmé hors de l'objet des applis (fichier tronqué après lui, clé sans valeur dans un objet voisin) se lit désormais. Avant, tout le fichier était rejeté et Steam restait en attente d'import à chaque démarrage. Le contrat (`contracts/platform.md`) le dit.

## Résultats

Médianes des deux séries, en millisecondes (la plus basse – la plus haute).

| Dossier | Étape | Avant | Après |
| --- | --- | --- | --- |
| 300 installés, 2 Mio | lecture du temps | 117 – 156 | 19,5 – 21,1 |
| | écriture | 32,6 | 5,5 – 5,6 |
| | import complet | 155 – 159 | 28,6 – 29,8 |
| 1 000 installés, 2 Mio | lecture du temps | 108 – 113 | 38,9 – 45,1 |
| | écriture | 316 – 321 | 18,6 – 19,4 |
| | import complet | 448 – 453 | 90,9 – 96,8 |
| 300 installés, 8 Mio | lecture du temps | 496 – 623 | 33,0 |
| | import complet | 513 – 525 | 37,8 – 40,2 |
| 30 installés, 512 Kio | lecture du temps | 24,9 – 27,3 | 1,6 |
| | import complet | 25,5 – 31,2 | 3,8 – 4,0 |

L'import complet est 5 à 13 fois plus rapide selon le dossier. La lecture du temps dépend surtout de l'objet des applis (3 000 applis : 1 Mio, d'où les 40 ms) ; le survol du reste du fichier coûte environ 2 ms par mégaoctet. Le conteneur est bruyant : d'une série à l'autre, la lecture des manifestes, qui n'a pas changé, varie de 7 à 11 ms pour 300 jeux. L'écriture croît comme le nombre de jeux quand ils viennent d'un seul launcher : 1 000 jeux en coûtent 3,5 fois plus que 300.

## Ce qui reste

- **L'objet des applis** est toujours lu en arbre par `keyvalues-parser` : environ 13 µs par appli. Un lecteur qui ne garderait que `Playtime` irait plus vite, mais devrait reprendre les règles d'échappement de la bibliothèque. Le gain se compterait en millisecondes, une fois au premier démarrage.
- **Les manifestes** : 7 à 11 ms pour 300 jeux installés, 20 à 25 ms pour 1 000, surtout l'ouverture des fichiers. Les mêmes manifestes sont relus par la relecture des catalogues ([classement.md](classement.md)).
- **Plusieurs launchers** : `find_game` compare encore le nom normalisé du titre à celui de chaque jeu connu qui n'a pas la source du titre. Avec un seul launcher, ce sont les jeux d'avant l'import ; avec plusieurs, les jeux des autres launchers aussi, d'où un coût en Rust qui croît avec le carré du nombre de jeux, petit devant SQLite (non mesuré).
- **Les autres launchers** n'ont pas été mesurés : GOG Galaxy et Lutris lisent une base SQLite, Heroic un fichier JSON par jeu, sans analyse de tout un fichier pour quelques valeurs.
- **Windows** n'a pas été mesuré : le dossier de Steam et le disque y diffèrent, pas le code.

## Garde-fous

- `prior_time_import_does_not_reread_the_games_for_each_title` (`crates/store/src/write/tests.rs`) compte les pas de la machine virtuelle de SQLite pour importer 100, puis 400 titres neufs. Le test exige moins de 6 fois plus de pas pour 4 fois plus de titres. Quand les jeux sont relus pour chaque titre : 108 151 pas contre 1 512 451 (14 fois plus), le test échoue.
- `a_text_broken_outside_the_apps_still_gives_them` (`crates/launchers/src/vdf.rs`) lit un texte que `keyvalues-parser` rejette, avant puis après l'objet des applis : la lecture rend l'objet, preuve que le reste n'est pas lu en arbre. `a_local_config_cut_short_after_the_apps_still_gives_their_times` (`crates/launchers/tests/steam.rs`) fait de même avec un `localconfig.vdf` coupé.
- `reading_the_apps_gives_what_the_full_read_gives` compare la lecture à celle de tout le texte, erreurs comprises, sur le fichier de test de Steam (par le survol) et sur des textes que le survol passe à la lecture complète. `two_casings_of_a_key_take_the_first_in_the_text` fixe la seule différence connue.
