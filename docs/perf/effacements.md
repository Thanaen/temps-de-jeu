# Effacements et purge à l'échéance

Passage performance du 2026-12-21 (#172). Secteur : les effacements annulables (une session, un jeu, « Ce n'est pas un jeu ») et leur purge, côté agent. Un effacement pose une échéance (`purge_after`, 8 s plus tard) sur les lignes visées. À l'échéance, `Store::purge_expired` supprime ce qui est échu, puis `Store::next_purge_at` cherche l'échéance suivante (`crates/store/src/purge.rs`). L'agent fait aussi ces deux appels à chaque démarrage (`Store::on_agent_start`, `Agent::start`). « Tout effacer » (`wipe_all`, puis `scrub`) est mesuré au passage.

## Banc

Le banc des agrégats ([agregats.md](agregats.md)), `cargo run --release -p tdj-store --example bench-stats -- [années] [jeux] [sessions par jour] [répétitions]`, gagne cinq lignes. Elles écrivent dans la base : chaque exécution part d'une copie fraîche, écrite sur le disque avant le chronomètre. Sans cette écriture, le premier `fsync` de l'opération mesurée écrivait aussi la copie, et son coût grandissait avec la base.

- `delete_game` : la suppression du jeu 1, l'un des dix jeux favoris du banc (échéance posée, sans purge) ;
- `purge (jeu)` : la purge qui suit cette suppression, avec toutes les sessions du jeu ;
- `purge (session)` : la purge qui suit la suppression d'une seule session ;
- `wipe_all` et `scrub` : « Tout effacer », puis la réécriture de la base.

Le démarrage de l'agent se mesure avec `cargo bench -p tdj-agent --bench agent_start -- <base> 21 300` ([demarrage-agent.md](demarrage-agent.md)). Sa base est celle de `bench-stats -- 5 300 6 1` (10 922 sessions), plus grande que celle de ce document-là (7 255 sessions) : les valeurs d'avant ne se comparent pas directement aux siennes.

Conditions : conteneur Linux, 4 cœurs Xeon à 2,3 GHz, build release, sans autre charge. Deux séries de 15 exécutions par version, sur 5 ans (10 922 sessions) et sur 10 ans (21 753 sessions) ; deux séries de 21 exécutions par version pour le démarrage.

## Ce qui limitait

La colonne `session.purge_after` n'avait pas d'index. La purge et la recherche de la prochaine échéance parcouraient donc toute la table des sessions, alors qu'il n'y a presque toujours rien, ou une poignée de lignes, à effacer :

- `purge_expired` supprime les sessions échues, celles des jeux échus et celles des programmes échus, en une requête à trois conditions reliées par `OR`. Une seule condition sans index suffit à faire parcourir toute la table. Plan de requête : `SCAN session` ;
- `next_purge_at` cherche le plus petit `purge_after` des sessions : un autre parcours complet.

Sur 5 ans, ces deux parcours coûtaient environ 1,1 ms et 0,5 ms (requêtes seules, module `sqlite3` de Python). Ils se payaient à chaque démarrage de l'agent, même sans rien à purger, et après chaque effacement. Le reste du coût d'un effacement est le `fsync` du commit, environ 0,4 ms ici (FR-007, [ecritures-du-suivi.md](ecritures-du-suivi.md)).

## Changement

Un index partiel, `session_purge ON session (purge_after) WHERE purge_after IS NOT NULL` (migration `0004_session_purge.sql`). Il ne contient que les sessions qui attendent leur effacement : il est vide en temps normal. Les points de contrôle d'une partie ne modifient pas `purge_after`, et SQLite ne touche pas un index dont aucune colonne ne change : les écritures du suivi n'ont rien de plus à faire.

Avec l'index, la purge lit chaque condition par son index (`MULTI-INDEX OR` : `session_purge`, `session_origin_game`, `session_program`). `next_purge_at` ajoute `WHERE purge_after IS NOT NULL` pour que SQLite choisisse l'index partiel ; le résultat ne change pas, `MIN` ignore les valeurs nulles. Créer l'index sur une base existante prend environ 2,5 ms sur 10 ans, une seule fois.

Les sorties ne changent pas : les tests existants de la purge passent sans modification.

## Résultats

Médianes des deux séries, en millisecondes.

| Opération | 5 ans, avant | 5 ans, après | 10 ans, avant | 10 ans, après |
| --- | --- | --- | --- | --- |
| `purge (session)` | 1,50 et 1,54 | 0,41 et 0,42 | 2,61 et 2,65 | 0,43 et 0,43 |
| `purge (jeu)` | 2,86 et 3,02 | 2,10 et 2,13 | 5,38 et 5,62 | 3,64 et 3,74 |
| `delete_game` | 0,37 et 0,43 | 0,40 et 0,45 | 0,42 et 0,43 | 0,43 et 0,43 |
| `wipe_all` | 16,4 et 16,5 | 16,6 et 17,0 | 29,8 et 31,1 | 30,7 et 30,8 |
| `scrub` | 1,93 et 2,09 | 1,85 et 1,85 | 2,32 et 2,57 | 2,40 et 2,48 |

La purge d'une session ne dépend plus de la longueur de l'historique : il reste le `fsync` du commit, comme pour `delete_game`. Celle d'un jeu baisse d'un tiers. Son reste grandit avec le nombre de sessions du jeu supprimé (environ 300 sur 5 ans, 600 sur 10 ans pour ce jeu favori) : c'est le travail de la suppression elle-même.

Démarrage de l'agent, 5 ans, médianes des deux séries :

| Étape | Avant | Après |
| --- | --- | --- |
| Clôture et purge | 1,36 et 1,31 | 0,29 et 0,31 |
| `Agent::start` | 7,95 et 7,65 | 6,09 et 6,12 |
| `Agent::start` + premier sondage | 9,66 et 9,43 | 7,90 et 7,98 |

`Agent::start` gagne environ 20 %. Le reste est surtout la fusion des sessions (5,2 à 5,5 ms, [demarrage-agent.md](demarrage-agent.md)).

« Tout effacer » ne change pas : 16 ms sur 5 ans, 30 ms sur 10 ans, pour un geste rare qui supprime toutes les lignes ; la réécriture de la base qui suit prend environ 2 ms. Rien à gagner là.

## Garde-fou

`purging_does_not_read_the_whole_history` (`crates/store/src/purge.rs`) compte les pas de la machine virtuelle de SQLite pour supprimer une session puis chercher l'échéance suivante, sur 200 et sur 2 000 jours d'historique. Sans l'index : 5 368 pas contre 48 568. Le test exige moins du double.
