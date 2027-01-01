# Contrat : échanges entre l'agent et l'interface

Socket local : tube nommé `\\.\pipe\temps-de-jeu-<utilisateur>` sous Windows, socket Unix `temps-de-jeu.sock` dans le répertoire d'exécution de l'utilisateur (`$XDG_RUNTIME_DIR`, ou le dossier de données de l'app sous macOS). Un message JSON par ligne, saut de ligne compris dans sa taille : 16 Mio au plus pour ce que l'agent reçoit (`MAX_LINE`, `pkg/platform/ipc.blood`), car toute session du même utilisateur peut lui écrire, et 256 Mio au plus pour ce qu'il envoie (`MAX_ANSWER`), car un export porte tout l'historique. Une réponse plus longue devient un échec `internal`. Le socket est aussi le verrou d'instance unique de l'agent (voir [research.md](../research.md), R12).

## Connexion

1. L'interface se connecte ; si personne n'écoute, elle lance `temps-de-jeu --agent` et réessaie pendant 2 secondes.
2. Premier message de chaque côté : `{"type":"hello","protocol":2,"app_version":"x.y.z"}`. Versions de protocole différentes : l'interface affiche qu'il faut redémarrer l'app, et l'agent continue de suivre. Il n'accepte alors que `quit`, dont la forme ne change jamais : « Quitter et arrêter le suivi » arrête ainsi un agent de toute version.

La version 2 (2026-12-31) ajoute `read` et `answer` : l'agent devient le seul processus qui ouvre la base.

## Agent → interface

```json
{"type":"live","now":1733500000000,
 "current":{"game_id":12,"name":"Hades II","session_started_at":1733496400000,"active_ms":3540000}|null,
 "today_active_ms":7260000,
 "unrecognized_pending":2,
 "precision":"full"|"degraded",
 "autostart":"enabled"|"disabled_by_user"|"not_registered",
 "update_available":"1.2.0"|null,
 "update_ready":false}
```

Envoyé à la connexion, à chaque changement, et toutes les 10 secondes pendant une session (l'interface interpole entre deux messages : les durées, affichées à la minute, changent à l'heure). Le passage du temps n'est pas un changement : ni `now`, ni, pendant une session, `current.active_ms` et `today_active_ms`.

`current` est le jeu en cours : parmi les sessions ouvertes d'un jeu, celle dont un processus a le premier plan, sinon celle qui a le plus de temps actif. Un programme non reconnu n'y est jamais, ni dans `today_active_ms`, ni un jeu qui attend sa suppression (`delete_game`). Une lecture de la base en échec ne les change pas : l'agent garde ce qu'il a lu en dernier, et relit au sondage suivant. `update_ready` dit que `update_available` est téléchargée et que rien n'empêche de l'installer (`install_update`) : il est faux pendant une session, et toujours hors d'une app installée. Absent, il vaut faux. `precision` vaut `degraded` quand le dernier sondage n'a pas pu lire le premier plan ou l'activité.

```json
{"type":"data_changed"}
```

Après toute écriture qui touche les stats : l'interface relit ce qu'elle affiche.

```json
{"type":"result","request_id":7,"ok":true,"undo_token":"u-81","undo_until":1733500008000}
{"type":"result","request_id":7,"ok":false,"error":"not_found"}
```

Codes d'erreur : `not_found`, `invalid`, `internal` (échec de l'agent : base, disque). Un résultat dont `ok` ne s'accorde pas avec les autres champs est refusé. Pour toutes les commandes, une seule règle sépare les deux premiers :

- `not_found` : l'objet n'existe pas, ou attend d'être effacé, et n'existe donc plus pour l'utilisateur. Attendent d'être effacés : un jeu ou une session pendant le délai d'annulation de leur suppression, un jeu dont tous les programmes sont écartés pendant leur délai (la purge l'efface avec eux), une session ou un programme suivi d'un jeu supprimé (ils partent avec lui).
- `invalid` : la commande est mal formée, ou contraire à l'état de l'objet, qui existe. Par exemple un jeton d'annulation expiré, un jeu fusionné visé par une autre commande que `split_game`, une session ouverte, ou un programme écarté pendant son délai d'annulation : il n'est pas effacé à l'échéance mais réduit à son nom, et c'est `undo` qui sert.

```json
{"type":"answer","request_id":9,"answer":{"kind":"library","games":[…]}}
```

La réponse à une lecture (voir « Lectures »).

## Lectures

L'interface n'ouvre jamais la base. Elle envoie une question, l'agent rend la réponse de même `kind` :

```json
{"type":"read","request_id":9,"query":{"kind":"history","period":{"kind":"week","first":"2026-11-30","last":"2026-12-06"},"now":0,"detail":{"kind":"day","day":"2026-11-30"}}}
```

| `kind` | Question | Réponse |
| --- | --- | --- |
| `week` | `week`, `now` (heure locale de l'interface) | `stats` : tout ce que montre l'accueil |
| `history` | `period`, `now`, `detail` (`day` ou `games`) | `history` |
| `library` | | `games` |
| `game` | `game` | `detail`, `null` si le jeu n'existe pas ou attend d'être effacé |
| `unrecognized` | | `programs` |
| `dismissed` | | `programs` |
| `program` | `program` | `state` : `game`, `unrecognized` ou `dismissed`, dès la décision ; `null` si le programme n'existe plus |
| `covers` | | `covers` |
| `settings` | | `settings` |
| `export` | `format` : `csv` ou `json` | `files` : le nom et le texte de chaque fichier ([export.md](export.md)) |

Les champs sont ceux de `Query` et `Answer`, dans `pkg/core/read.blood`.

- Chaque réponse vient d'un seul instantané de la base : ses totaux se recoupent.
- Une lecture qui échoue rend un `result` en erreur `internal`. Une réponse trop longue pour une ligne aussi.
- Une réponse reste vraie jusqu'au `data_changed` suivant. L'interface redemande alors ce qu'elle affiche.
- L'interface attend une réponse 2 secondes. Elle attend 30 secondes un export et `wipe_all`.
- L'agent lit entre deux sondages, sur le fil du suivi.
- Sans agent, ou avec un agent d'une autre version de protocole, l'interface n'a rien à lire : elle garde ses dernières réponses et le dit.

## Interface → agent

Chaque commande porte un `request_id`. Les commandes annulables renvoient un `undo_token` valable jusqu'à `undo_until`. Chaque fenêtre de l'interface envoie ses commandes l'une après l'autre, chacune sur sa connexion : la suivante part quand la précédente a sa réponse ou l'a attendue en vain. L'agent les reçoit ainsi dans l'ordre des gestes de l'utilisateur, sauf après une commande restée sans réponse à temps, qui peut encore arriver plus tard.

| Commande | Champs | Exigence | Annulable |
| --- | --- | --- | --- |
| `mark_not_game` | `game_id` ou `program_id` ; un jeu fusionné est refusé (`invalid`) | FR-020, FR-021 | oui |
| `mark_game` | `program_id`, `game_id` facultatif (rattacher à un jeu existant, qui ne soit pas fusionné : `invalid` sinon) | FR-021 | non |
| `rename_game` | `game_id`, `name`, pris sans les espaces qui l'entourent (vide = revenir au nom officiel ou détecté) ; un jeu fusionné est refusé (`invalid`) | FR-022 | non |
| `merge_games` | `source_id`, `target_id` ; les jeux déjà fusionnés dans `source_id` passent dans `target_id`. Refusé vers soi-même, depuis ou vers un jeu fusionné (`invalid`) | FR-025 | non (on sépare) |
| `split_game` | `game_id` d'un jeu fusionné (`invalid` sinon) : il retrouve ses sessions, et lui seul | FR-025 | non |
| `delete_session` | `session_id` d'une session close : une session ouverte est refusée (`invalid`), une session déjà supprimée aussi (`not_found`) | FR-023 | oui |
| `delete_game` | `game_id`, avec les jeux fusionnés dans le sien ; un jeu fusionné est refusé (`invalid`). S'il tourne, sa session repart de zéro à l'échéance | FR-026 | oui |
| `undo` | `undo_token` | | |
| `restore_dismissed` | `program_id` d'un programme écarté dont le délai d'annulation est passé (`not_found` s'il n'existe pas, `invalid` sinon) : il redevient non reconnu, et sera proposé la prochaine fois qu'il tourne | FR-024 | non |
| `wipe_all` | `confirmed: true` | FR-026 | non, confirmation dans l'interface |
| `set_setting` | `key`, `value` : `internet_access`, `1` ou `0` ; toute autre paire est refusée (`invalid`) | FR-036 | non |
| `refresh_metadata` | `game_id` ; réservée : l'interface ne l'envoie pas et l'agent répond `internal` | FR-035 | non |
| `install_update` | ; refusé (`invalid`) quand `update_ready` serait faux. Une fois la réponse partie, l'agent s'arrête, la fenêtre se ferme, et la nouvelle version la rouvre | FR-038 | non |
| `quit` | | « Quitter et arrêter le suivi » | non |

L'export (FR-031) passe par la lecture `export` : l'agent rend le texte des fichiers, l'interface les écrit dans le dossier choisi. Il part sur un fil à part des commandes : un disque lent ne les retient pas.

## Fenêtre principale

Une seule fenêtre principale par utilisateur. Au lancement, l'interface tient un second socket, à côté de celui de l'agent et selon le même verrou d'instance unique (avec son propre fichier de verrou) : `\\.\pipe\temps-de-jeu-<utilisateur>-fenetre` sous Windows, `temps-de-jeu-fenetre.sock` ailleurs. S'il est déjà tenu, elle s'y connecte et envoie `{"type":"show"}`. L'interface qui le tient ramène sa fenêtre au premier plan, restaurée si elle était réduite, ou la rouvre si elle l'a fermée (macOS garde l'app sans fenêtre), puis répond `{"type":"shown"}`. La nouvelle interface relance alors l'agent s'il ne répond pas, et s'arrête sans ouvrir de fenêtre. Sans réponse en 2 secondes, elle ouvre la sienne : deux fenêtres valent mieux qu'aucune.

Le menu de l'icône, le popover, l'icône du Dock (relayée par l'agent) et un nouveau lancement de l'app passent tous par là. Sous macOS, un clic sur l'icône du Dock de l'interface elle-même la montre de la même façon. Ce socket ne fait partie d'aucun protocole versionné : `show` et `shown` gardent leur forme. Le popover n'y touche pas.
