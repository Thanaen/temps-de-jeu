# Guide de validation : Amis de jeu

## Sans jouer

```sh
cargo test --workspace --locked
cargo test -p tdj-agent -p tdj-net -p tdj-store --locked --features tdj-agent/perso perso
```

Steam ouvert et connecté, sous Windows ; compte les amis sans en nommer aucun :

```sh
cargo test -p tdj-platform the_running_client_lists_friends -- --ignored --nocapture
```

Attendu : autant d'identifiants valides et de noms que d'amis.

## En jouant

Construire avec `cargo build -p temps-de-jeu --features perso`. Définir `TDJ_DATA_DIR` et `TDJ_IPC_ENDPOINT` ([README](../../README.md)), puis lancer l'app et un jeu Steam.

| Scénario | Attendu |
| --- | --- |
| US 1, 1 : 10 minutes dans la partie d'un ami | la session le nomme, avec 8 à 10 minutes ensemble |
| US 1, 2 : un ami sur un autre serveur du même jeu | il n'apparaît pas |
| US 1, 4 : un jeu qui ne dit rien des parties | l'ami est « sur le jeu en même temps » sur la fiche ; resté au moins la moitié du temps actif, la session le dit « aussi en jeu », jamais « avec » |
| US 1, 5 : fermer Steam pendant un jeu sans protection Steam | le temps continue |
| US 3, 1 : supprimer la session, puis annuler | les amis partent, puis reviennent |
| US 3, 4 : exporter | `temps-de-jeu-amis.csv`, et `friends` dans le JSON |

Quels jeux sont couverts, sur la base :

```sql
SELECT g.detected_name, SUM(s.placed_ms) * 100 / MAX(SUM(s.active_ms), 1) AS couvert
FROM session s JOIN game g ON g.id = s.origin_game_id
WHERE s.placed_ms IS NOT NULL GROUP BY g.id;
```

## Sobriété (SC-003)

Un relevé seul est mesuré dans [research.md](research.md), R3. Reste à comparer, un jeu Steam lancé pendant une heure, le processeur et la mémoire de l'agent perso au budget de [docs/perf/sobriete.md](../../docs/perf/sobriete.md).
