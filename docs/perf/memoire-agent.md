# Mémoire résidente du suivi, fenêtre fermée

Passage performance du 2026-12-16 (#132). Secteur : la mémoire résidente de l'agent (`temps-de-jeu --agent`) quand la fenêtre est fermée. Budget : moins de 50 Mo en moyenne sur une heure de jeu (SC-006). Le plan a choisi un seul exécutable pour l'agent et l'interface (`specs/001-suivi-temps-de-jeu/research.md`, R2). Ce passage chiffre ce que coûte ce choix.

## Bancs

- `scripts/bench-agent.sh jeu 3 120 300` : le vrai agent en release, un jeu Steam factice ouvert, 300 processus inactifs ajoutés, trois exécutions de 120 s dans un dossier jetable (`TDJ_DATA_DIR`, `HOME` et `XDG_*` temporaires). Il donne la mémoire résidente maximale de chaque exécution et, depuis ce passage, sa répartition à la fin : code de l'exécutable, autres pages de l'exécutable (données en lecture seule, relogées au chargement, modifiables), autres fichiers (les bibliothèques partagées, surtout), mémoire anonyme (tas, piles, `.bss`). Les quatre parts ne se recouvrent pas et leur somme est la mémoire résidente du moment (`/proc/<pid>/smaps`).
- `crates/agent/examples/agent-only.rs` : la même fonction `tdj_agent::run`, compilée seule, sans l'interface. `cargo build --release -p tdj-agent --example agent-only`, puis `TDJ_BENCH_BIN=target/release/examples/agent-only scripts/bench-agent.sh jeu 3 120 300`.

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, release de main (bb900a7), sans bus D-Bus de session (l'icône de la zone de notification n'est pas affichée). Rien n'était compilé pendant les mesures. Exécutables : 67 Mo pour `temps-de-jeu`, 18 Mo pour `agent-only`.

## Résultats

Deux séries de trois exécutions par exécutable, lancées l'une après l'autre. Médiane (min – max), en Mo.

| | `temps-de-jeu --agent` | `agent-only` |
| --- | --- | --- |
| Mémoire résidente max, série 1 | 19,5 (19,0 – 20,0) | 13,8 (13,7 – 13,8) |
| Mémoire résidente max, série 2 | 17,3 (17,3 – 17,7) | 12,4 (12,1 – 12,4) |
| À la fin de la série 2 : code de l'exécutable | 7,8 | 6,3 |
| … autres pages de l'exécutable | 4,6 | 1,6 |
| … autres fichiers (bibliothèques) | 3,1 | 2,5 |
| … mémoire anonyme | 1,9 | 1,9 |

Le maximum varie jusqu'à 2 Mo d'une série à l'autre pour le même exécutable, comme relevé dans [boucle-de-suivi.md](boucle-de-suivi.md). L'écart entre les deux exécutables, lui, reste de 5 à 6 Mo (28 à 29 %). Processeur, réveils, lectures et écritures sont les mêmes pour les deux (0,022 % d'un cœur, 15 réveils par minute).

## Ce qui limite

Mesuré : l'écart est fait de 3 Mo d'autres pages de l'exécutable, 1,5 Mo de code et 0,6 Mo d'autres fichiers ; la mémoire anonyme est la même. Les causes ci-dessous sont déduites, pas mesurées :

- **Autres pages de l'exécutable** (3 Mo) : un exécutable PIE reloge ses données à pointeurs au chargement, avant `main`, que l'interface serve ou non ; et les données en lecture seule de l'agent sont probablement mêlées à celles de l'interface, ramenées par blocs avec elles.
- **Code** (1,5 Mo) : le code de l'agent est réparti parmi celui de l'interface, et le noyau ramène les pages voisines de celles qu'il touche.
- **Autres fichiers** (0,6 Mo) : probablement les bibliothèques liées en plus pour l'interface.
- Hors données relogées, ces pages sont adossées au fichier : le système peut les reprendre sous pression mémoire sans écrire sur le disque.

## Décision

Aucun changement de code. Un exécutable d'agent séparé économiserait 5 à 6 Mo, soit 28 à 29 % : au-dessus du seuil de 20 % de la méthode. Mais il défait le choix R2 du plan (deux fichiers à installer, à inscrire au démarrage, à mettre à jour ensemble, et le popover lancé depuis l'autre exécutable), pour un budget déjà tenu avec une marge de 2,5 au pire. À reconsidérer si les mesures sur Windows ou macOS (case SC-006 de l'epic #8) approchent le budget.

`agent-only` reste dans le dépôt pour refaire la comparaison, et la répartition reste dans `bench-agent.sh`.
