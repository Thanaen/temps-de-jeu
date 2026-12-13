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

- **Accueil.** Ses requêtes de la semaine passent par l'index `session_local_date` (moins de 0,1 ms). Mais le début du suivi, `MIN(started_at + décalage)` sur toutes les sessions comptées, lit toute la table (étape `SEARCH s` sans index). C'est la quasi-totalité des 4,4 ms, et le coût grandit avec chaque jour joué.
- **Fiche d'un jeu.** Le filtre `t.id = ?1` porte sur le jeu pour les stats, `COALESCE(g.merged_into, g.id)`, qu'aucun index ne connaît. SQLite lit alors toutes les sessions pour garder celles du jeu : `SCAN s` pour la liste des sessions, `SCAN s USING INDEX session_local_date` (tout l'index, dans l'ordre des jours) pour le temps par jour.
- **Liste Jeux.** Elle additionne toutes les sessions de tous les jeux : le travail grandit forcément avec l'historique.
- **Total du jour.** Il passe par l'index des dates : 14 µs, rien à gagner.

## Changement

- **Début du suivi** (`stats.rs`, `tracking_start`). `local_date` est la date murale du début d'une session (FR-054), donc la première session comptée tombe le jour local le plus ancien. La requête trouve ce jour par l'index des dates, en s'arrêtant à la première session comptée, puis prend le minimum de ce seul jour. Le résultat est le même.
- **Fiche** (`counted.rs`, `OF_GAME`). La condition `t.id = ?1` est complétée par `s.origin_game_id IN (le jeu et ceux fusionnés dans le sien)`. Le résultat ne change pas, et SQLite passe par l'index `session_origin_game`.
- **Garde-fous** : `stats::tests::the_home_screen_does_not_read_the_whole_history` et `game_detail::tests::a_game_page_reads_only_its_own_sessions` comptent les pas de la machine virtuelle de SQLite (`progress_handler`, fonction `hooks` de rusqlite pour les tests seulement). Ils les comptent sur un historique de 200 jours puis de 2 000 jours d'un autre jeu, l'accueil et la fiche du jeu 1 ayant la même chose à montrer. Le travail ne doit pas doubler : il est identique aujourd'hui (2 323 pas pour l'accueil, 1 208 pour la fiche, aux deux longueurs). L'ancien début du suivi passe de 9 586 à 72 586 pas, l'ancien temps par jour de la fiche, seul, de 3 982 à 29 182 : chaque test échoue. Un comptage ne dépend ni de la machine, ni du libellé des plans de SQLite. Les tests de `stats`, `game_detail` et `library` vérifient que les sorties n'ont pas changé, fusions et effacements compris.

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
- **Historique** (L20, mesuré le 12 décembre 2026 avec ce banc, 31 exécutions, sur la machine de développement) : `history_period` lit un mois et les sessions d'un jour en 75 µs sur 5 ans et 80 µs sur 10 ans ; une année et ses jeux en 1,9 ms dans les deux cas. Le coût suit la période lue, pas la longueur de l'historique, et le test `a_month_or_a_year_does_not_read_the_whole_history` le garde. Les plans de requête passent tous par l'index `session_local_date`.
- **Comparaison des périodes** (L21, mesuré le 13 décembre 2026, 5 ans, deux passages alternés avec la version d'avant) : `history_period` somme aussi la période d'avant, arrêtée à l'heure qu'il est pour la période en cours, dans le même instantané. Le mois passe de 100 à 210–260 µs, l'année de 2,7 à 3,7 ms : une période de plus lue par le même index, et l'Historique ne relit la période en cours qu'une fois par minute. Le test `a_month_or_a_year_does_not_read_the_whole_history` vérifie que la période d'avant est bien lue et que le coût ne suit toujours pas la longueur de l'historique (800 puis 8 000 jours).
- **Comparaison de périodes** (L21) : à mesurer avec ce banc quand elle existera.
