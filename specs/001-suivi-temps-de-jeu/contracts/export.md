# Contrat : formats d'export

FR-031, US 7 scénario 1 : toutes les sessions avec les champs de l'entité Session, et les temps antérieurs. Les sessions en attente d'effacement et celles des programmes non reconnus ou écartés ne sont pas exportées. Instants en ISO 8601 avec décalage local ; durées en secondes entières. Chaque session est rattachée au jeu résolu (`COALESCE(merged_into, id)`, voir [data-model.md](../data-model.md)) : les sessions d'un jeu fusionné restent sous un seul jeu visible, et l'export ne cite jamais un jeu masqué par une fusion.

L'agent écrit le texte des fichiers (`pkg/store/export.blood`) et le rend à l'interface, qui les enregistre dans le dossier choisi ([ipc.md](ipc.md), « Lectures »).

## CSV

Un tableau simple par fichier : `temps-de-jeu-sessions.csv` et `temps-de-jeu-temps-anterieur.csv`, et `temps-de-jeu-amis.csv` si des amis ont été vus ([002-amis-de-jeu](../../002-amis-de-jeu/data-model.md)). UTF-8 avec BOM (ouverture correcte dans un tableur), séparateur virgule, en-têtes en anglais.

`temps-de-jeu-sessions.csv` :

| Colonne | Exemple |
| --- | --- |
| `game` | `Hades II` (nom affiché) |
| `start` | `2026-12-06T21:14:03+01:00` |
| `end` | `2026-12-06T22:55:41+01:00` |
| `local_date` | `2026-12-06` |
| `active_seconds` | `5390` |
| `launched_seconds` | `6098` |
| `detection` | `launcher:steam` |
| `precision` | `full` |

`temps-de-jeu-temps-anterieur.csv` : `game`, `launcher`, `total_seconds`, `imported_at`.

`temps-de-jeu-amis.csv`, une ligne par ami et par session : `game`, `start` (celui de la session), `friend`, `launcher`, `external_id`, `together_seconds`, `possible_seconds`.

## JSON

Un fichier `temps-de-jeu.json` :

```json
{
  "format": "temps-de-jeu-export",
  "version": 1,
  "exported_at": "2026-12-07T10:00:00+01:00",
  "games": [
    {"id": 12, "name": "Hades II", "sources": [{"launcher": "steam", "external_id": "1145350"}]}
  ],
  "sessions": [
    {"game_id": 12, "start": "…", "end": "…", "local_date": "2026-12-06",
     "active_seconds": 5390, "launched_seconds": 6098,
     "detection": "launcher:steam", "precision": "full",
     "friends": [{"launcher": "steam", "external_id": "7656…", "name": "Ada",
                  "together_seconds": 5100, "possible_seconds": 0}]}
  ],
  "prior_time": [
    {"game_id": 12, "launcher": "steam", "total_seconds": 151200, "imported_at": "…"}
  ]
}
```

Le champ `version` augmente à chaque changement incompatible ; ajouter un champ ne change pas la version.
