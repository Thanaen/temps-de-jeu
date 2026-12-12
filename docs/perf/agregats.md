# Agrégats des statistiques

Passage performance du 2026-12-12 (#95). Secteur : les lectures que l'interface fait à chaque affichage et que l'agent fait à chaque écriture. Il y a l'accueil (`week_stats`), la liste Jeux (`library`), la fiche d'un jeu (`game_detail`) et le total du jour de l'agent (`today_active_ms`). Le calendrier et la comparaison de périodes (L20, L21) n'existent pas encore.

## Banc

`cargo run --release -p tdj-store --example bench-stats -- [années] [jeux] [sessions par jour] [répétitions]` (`crates/store/examples/bench-stats.rs`). Le banc crée une base dans le dossier temporaire et la remplit d'un historique synthétique toujours identique (générateur congruentiel, graine fixe). Il y met en moyenne le nombre de sessions par jour demandé, dont un quart sur dix jeux favoris, et le jeu 1 est l'un d'eux. Il appelle chaque requête une fois à blanc, puis le nombre de fois demandé, et rend la médiane, le minimum et le maximum. `TDJ_BENCH_KEEP=1` garde la base, pour lire les plans avec `EXPLAIN QUERY PLAN`.

Deux historiques :
- « 5 ans » : `5 300 6`, 10 922 sessions ;
- « 10 ans » : `10 600 10`, 36 493 sessions, un joueur très assidu.

Conditions de la mesure : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, release de main (0150a86) avant, de la branche après, trois séries de 31 appels par binaire, lancées l'une après l'autre sans autre charge.

## Ce qui limitait

`EXPLAIN QUERY PLAN` sur la base du banc :

- **Accueil.** Ses requêtes de la semaine passent par l'index `session_local_date` (moins de 0,1 ms). Mais le début du suivi, `MIN(started_at + décalage)` sur toutes les sessions comptées, lit tout l'historique (`SCAN s`). C'est 4,4 des 4,4 ms, et le coût grandit avec chaque jour joué.
- **Fiche d'un jeu.** Le filtre `t.id = ?1` porte sur le jeu pour les stats, `COALESCE(g.merged_into, g.id)`, qu'aucun index ne connaît. Avec l'ordre des sessions (`ORDER BY started_at`) ou le regroupement par jour, SQLite lit alors toutes les sessions pour garder celles du jeu.
- **Liste Jeux.** Elle additionne toutes les sessions de tous les jeux : le travail grandit forcément avec l'historique.
- **Total du jour.** Il passe par l'index des dates : 14 µs, rien à gagner.

## Changement

- **Début du suivi** (`stats.rs`, `TRACKING_START`). `local_date` est la date murale du début d'une session (FR-054), donc la première session comptée tombe le jour local le plus ancien. La requête trouve ce jour par l'index des dates, en s'arrêtant à la première session comptée, puis prend le minimum de ce seul jour. Le résultat est le même.
- **Fiche** (`counted.rs`, `OF_GAME`). La condition `t.id = ?1` est complétée par `s.origin_game_id IN (le jeu et ceux fusionnés dans le sien)`. Le résultat ne change pas, et SQLite passe par l'index `session_origin_game`.
- **Garde-fou** : `counted::tests::home_and_game_queries_do_not_read_the_whole_history` lit le plan des trois requêtes concernées (sessions et jours de la fiche, début du suivi) et refuse toute lecture complète de la table `session`. Le test échoue avec l'une ou l'autre des anciennes requêtes. Les tests de `stats`, `game_detail` et `library` vérifient que les sorties n'ont pas changé, fusions et effacements compris.

## Résultats

Médiane des trois séries, en microsecondes (min – max des médianes).

| Requête | 5 ans avant | 5 ans après | 10 ans avant | 10 ans après |
| --- | --- | --- | --- | --- |
| `week_stats` (accueil) | 4 420 (4 391 – 4 467) | 172 (170 – 174) | 15 802 (15 628 – 16 494) | 224 (210 – 272) |
| `game_detail` (fiche du jeu 1) | 4 742 (4 583 – 4 747) | 557 (555 – 587) | 17 693 (17 191 – 18 357) | 2 200 (2 180 – 2 275) |
| `library` (liste Jeux) | 7 270 (7 138 – 7 360) | inchangée | 26 680 (26 089 – 26 829) | inchangée |
| `today_active_ms` (agent) | 14 | 14 | 14 | 15 |

L'accueil est 26 fois plus rapide sur 5 ans et 70 fois sur 10 ans : son coût ne dépend plus de la longueur de l'historique. La fiche du jeu le plus joué est 8 fois plus rapide. Ce qui reste est proportionnel à ses propres sessions (près de 1 000 sur 10 ans), dont chacune est convertie deux fois en heure murale.

## Ce qui reste

- **Liste Jeux** : 7 ms sur 5 ans, 27 ms sur 10 ans. Un essai a d'abord additionné les sessions par jeu d'origine, sans jointure, puis rattaché ces quelques lignes aux jeux pour les stats. Il gagnait 18 % sur 5 ans mais perdait 19 % sur 10 ans : les lectures par l'index du jeu d'origine coûtent plus que les jointures évitées. Il n'est pas gardé. Pour aller plus loin, il faudrait un index couvrant ou des totaux tenus à jour par l'agent. Chacun ajoute des écritures à chaque point de contrôle (voir [ecritures-du-suivi.md](ecritures-du-suivi.md)), pour une liste qui reste loin des 3 s de SC-005.
- **Calendrier et comparaison de périodes** (L20, L21) : à mesurer avec ce banc quand ils existeront.
