# Mémoire résidente du suivi, fenêtre fermée

Passage performance du 2026-12-16 (#132). Secteur : la mémoire résidente de l'agent (`temps-de-jeu --agent`) quand la fenêtre est fermée. Budget : moins de 50 Mo en moyenne sur une heure de jeu (SC-006). Le plan a choisi un seul exécutable pour l'agent et l'interface (`specs/001-suivi-temps-de-jeu/research.md`, R2). Ce passage chiffre ce que coûte ce choix.

## Bancs

- `scripts/bench-agent.sh jeu 3 120 300` : le vrai agent en release, un jeu Steam factice ouvert, 300 processus inactifs ajoutés, trois exécutions de 120 s. Il donne la mémoire résidente maximale de chaque exécution (voir [boucle-de-suivi.md](boucle-de-suivi.md)).
- `crates/agent/examples/agent-only.rs` : le même agent, la même fonction `tdj_agent::run`, compilé seul, sans l'interface. `cargo build --release -p tdj-agent --example agent-only`, puis `TDJ_BENCH_BIN=target/release/examples/agent-only scripts/bench-agent.sh jeu 3 120 300`.
- Répartition : agent lancé seul 25 s, au repos, dans un dossier jetable, puis lecture de `/proc/<pid>/smaps` (pages de l'exécutable par droits d'accès, bibliothèques, mémoire anonyme). Une fois sans bus D-Bus, une fois avec un bus de session (`dbus-launch`), qui fait vivre l'icône de la zone de notification (`ksni`).

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, release de main (bb900a7). Rien n'était compilé pendant les mesures. Exécutables : 67 Mo pour `temps-de-jeu`, 18 Mo pour `agent-only`.

## Résultats

Mémoire résidente maximale, `bench-agent.sh` (médiane, min – max de trois exécutions) :

| Exécutable | Mémoire résidente |
| --- | --- |
| `temps-de-jeu --agent` | 19,5 Mo (19,0 – 20,0) |
| `agent-only` | 13,8 Mo (13,7 – 13,8) |

Processeur, réveils, lectures et écritures sont les mêmes pour les deux (0,022 % d'un cœur, 15 réveils par minute).

Répartition au repos, en Mo :

| | `temps-de-jeu --agent` | `agent-only` |
| --- | --- | --- |
| Code de l'exécutable (`r-xp`) | 7,6 | 7,5 |
| Données en lecture seule (`r--p`) | 3,1 | 1,3 |
| Données relogées au chargement (`r--p`, ex-RELRO) | 1,4 | 0,3 |
| Bibliothèques (libc, libm, chargeur) | 3,0 | 2,5 |
| Mémoire anonyme (tas, piles) | 2,9 | 1,7 |
| **Total sans bus D-Bus** | **16,4** | **13,0** |
| **Total avec bus D-Bus** | **18,0** | **13,4** |

## Ce qui limite

- **Le code touché est celui de l'agent.** 7,5 Mo de code résident dans les deux cas : l'interface embarquée ne fait pas toucher plus de code. Ce sont des pages de l'agent et de ses dépendances, que le noyau ramène par blocs à la première exécution ; ce passage ne les a pas réparties par bibliothèque.
- **L'écart vient des données de l'exécutable complet.** Données relogées au chargement (1,1 Mo de plus) : le chargeur d'un exécutable PIE les écrit toutes avant `main`, que l'interface serve ou non. Données en lecture seule (1,8 Mo de plus) : l'agent n'en lit qu'une partie, mais elles sont mêlées à celles de l'interface et ramenées par blocs. Et 1,2 Mo de mémoire anonyme, non détaillé.
- Ces pages sont propres et adossées au fichier, sauf les données relogées : le système peut les reprendre sous pression mémoire sans écrire sur le disque. Le chiffre résident est donc un plafond.

L'agent pèse 3 Mo de plus qu'au relevé du banc de sobriété du 15 décembre (16,6 Mo, [sobriete.md](sobriete.md)) ; l'agent a grandi depuis (teinte des jaquettes, nettoyage des sessions au démarrage). L'écart n'a pas été détaillé.

## Décision

Aucun changement de code. Un exécutable d'agent séparé économiserait 5,7 Mo, soit 29 % : au-dessus du seuil de 20 %, mais loin du facteur 10 visé, pour un budget déjà tenu avec une marge de 2,5. Il défait le choix R2 du plan : deux fichiers à installer, à inscrire au démarrage, à mettre à jour ensemble, et un popover lancé depuis l'autre exécutable. À reconsidérer si les mesures sur Windows ou macOS (case SC-006 de l'epic #8) approchent le budget.

`agent-only` reste dans le dépôt comme banc, pour refaire la comparaison.
