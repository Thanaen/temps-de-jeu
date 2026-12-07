# Panel de détection

Deux listes fixées servent à mesurer la détection toujours de la même façon :

- [`games.toml`](games.toml) : le panel de **SC-001**, 50 jeux répartis entre Windows (26), Linux (15) et macOS (9), et entre les launchers de FR-002. Il comprend des jeux lancés sans launcher, par Proton et par Wine, et un émulateur par OS (FR-057). Objectif : au moins 95 % de jeux détectés et bien nommés, soit au plus 2 échecs.
- [`non-games.toml`](non-games.toml) : le corpus de **SC-002**, des programmes qui ne sont pas des jeux (navigateurs, outils de développement, bureautique, lecteurs vidéo, launchers sans jeu en cours, FR-004), sur les trois OS. Objectif : aucun faux positif.

Les champs sont décrits en tête de chaque fichier. Sous macOS, `executables` donne le paquet `.app` plutôt que le binaire qu'il contient.

## Comment s'en servir

- `crates/core/tests/panel.rs` charge les deux fichiers et vérifie qu'ils restent complets : 50 jeux, identifiants uniques, chaque launcher de FR-002 représenté, un émulateur par OS, les cinq catégories de FR-004 sur chaque OS, aucun exécutable à la fois jeu et non-jeu.
- Les tests du classement (T020) passent le corpus dans les règles de research.md R8.
- L'outil du lot L28 (T075) rejoue le panel et le corpus sur une vraie machine et sort le taux de jeux bien nommés et la liste des faux positifs.

Un nom est bien trouvé quand il est égal au champ `name`, sans tenir compte de la casse ni des symboles ™ et ®. Steam écrit par exemple « ELDEN RING ».

Un programme du corpus classé « non reconnu » n'est pas un faux positif : il n'entre dans aucune statistique tant que l'utilisateur n'a pas tranché (glossaire de la spec). Seul le classement « jeu » en est un.

## Ce qui reste à vérifier

Les noms d'exécutables viennent de sources publiques, pas encore d'une installation réelle. Le premier passage du panel sur matériel (L28) les confirme. Quand un nom diffère, on corrige la ligne dans la même PR que la mesure.

Le jeu `windows-direct-minecraft` est un cas difficile assumé : l'édition Java tourne dans `javaw.exe`, comme beaucoup d'outils, et aucune règle ne le reconnaît encore. Il compte parmi les 2 échecs permis.

L'app Xbox et le Game Pass sont hors du panel, comme hors de la liste minimale de FR-002 (choix par défaut, en attente de confirmation).

## Enrichir les listes

- **Panel** : il reste à 50 jeux. Pour en changer un, remplacer une ligne de la même case (même OS et même source), pour garder la répartition. Changer le panel change la mesure : le dire dans la PR.
- **Corpus** : il peut grandir librement. Chaque faux positif constaté y entre, avec une `note` qui dit ce qui l'a trompé.
- Les deux : `cargo test -p tdj-core --test panel` doit passer.
