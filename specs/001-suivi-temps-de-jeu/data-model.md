# Modèle de données : Suivi automatique du temps de jeu

**Plan** : [plan.md](plan.md) · **Spec** : [spec.md](spec.md) (section « Entités clés »)

Base SQLite locale (voir [research.md](research.md), R3), ouverte par l'agent seul : l'interface lui demande ce qu'elle affiche ([contracts/ipc.md](contracts/ipc.md), « Lectures »). La réécriture en Blood du 2026-12-31 n'a pas changé le schéma. Instants en millisecondes UTC (`INTEGER`), durées en millisecondes. Les noms de tables et de colonnes sont en anglais, comme le code.

## Vue d'ensemble

```text
game ──< game_source            (un jeu, plusieurs sources : FR-003)
  │
  ├──< program                  (plusieurs exécutables par jeu)
  │       │
  │       └──< session          (chaque session garde son jeu d'origine : FR-025)
  │
  ├──< prior_time               (temps antérieur par launcher : FR-032)
  └──1 game_metadata            (nom officiel, jaquette : FR-034, FR-035)

setting, app_state              (conservés par « Tout effacer » : FR-026, FR-032)
```

## Entités

### game

Un titre, quels que soient le launcher et l'exécutable.

| Colonne | Type | Règle |
| --- | --- | --- |
| `id` | INTEGER PK | |
| `detected_name` | TEXT NOT NULL | nom trouvé par la détection (launcher, catalogue, ou nom de fichier) |
| `custom_name` | TEXT NULL | renommage de l'utilisateur (FR-022), sans les espaces qui l'entourent ; prioritaire à l'affichage. NULL rend le nom officiel ou détecté |
| `merged_into` | INTEGER NULL → game.id | fusion (FR-025) ; NULL sinon. Une seule profondeur : on fusionne toujours vers un jeu non fusionné, et un jeu fusionné à son tour emmène ceux qu'il avait absorbés |
| `created_at` | INTEGER NOT NULL | |
| `purge_after` | INTEGER NULL | suppression annulable en cours (FR-026) ; ses sessions sortent des stats avec lui |

Nom affiché : `custom_name`, sinon `game_metadata.official_name`, sinon `detected_name`.

### game_source

| Colonne | Type | Règle |
| --- | --- | --- |
| `game_id` | INTEGER → game.id | |
| `launcher` | TEXT NOT NULL | `steam`, `epic`, `gog`, `battlenet`, `ea`, `ubisoft`, `lutris`, `heroic`, `mac_app_store`, `catalog`, `emulator`, `manual` |
| `external_id` | TEXT NOT NULL | identifiant chez le launcher (AppID Steam, etc.) |
| `metadata_unknown` | INTEGER NOT NULL, 0 par défaut | 1 quand cette source a répondu ne pas connaître le jeu : elle n'est plus demandée, le jeu l'est à sa source suivante (migration `0003_source_unknown`) |
| | | UNIQUE (`launcher`, `external_id`) |

### program

Un exécutable, dans l'un de trois états.

| Colonne | Type | Règle |
| --- | --- | --- |
| `id` | INTEGER PK | |
| `identity` | TEXT NOT NULL UNIQUE | clé de reconnaissance : chemin normalisé de l'exécutable, ou `steam:<appid>` quand l'identifiant du launcher est connu, sauf pour un exécutable de la liste d'exclusion (outils de Steam et de Wine), qui garde son chemin |
| `display_name` | TEXT NOT NULL | nom de fichier lisible |
| `state` | TEXT NOT NULL | `game`, `unrecognized`, `dismissed` |
| `game_id` | INTEGER NULL → game.id | obligatoire si `state = game` ; NULL si `unrecognized` ; un programme `dismissed` le garde pendant le délai d'annulation, puis la purge le vide |
| `decided_by_user` | INTEGER NOT NULL | 1 si l'état vient d'une correction (principe II : la détection ne la contredit jamais) |
| `purge_after` | INTEGER NULL | passage à « pas un jeu » annulable en cours (FR-020, FR-021) |

Transitions :

```text
            détection         « C'est un jeu » ou promotion (*)
(inconnu) ───────────▶ unrecognized ─────────────────▶ game
    │                    │      ▲                       │
    │ détection          │ (a)  │ (b)                   │ « Ce n'est pas un jeu »
    ▼                    ▼      │                       ▼
  game                 dismissed ◀──────────────────────┘
```

(a) « Pas un jeu ». (b) Retiré de la liste des programmes écartés (FR-024) (**).

(*) Promotion automatique, sans l'utilisateur : un programme `unrecognized` dont `decided_by_user = 0` devient `game` quand un catalogue ou un launcher le reconnaît ensuite (jeu installé après son premier lancement, catalogue relu toutes les 15 minutes, ou plus tôt quand un programme nouveau apparaît). Ses sessions sans jeu d'origine prennent ce jeu, comme pour « C'est un jeu ». Le principe II ne protège que les décisions de l'utilisateur : un programme tranché (`decided_by_user = 1`) ou `dismissed` n'est jamais promu.

Un programme `game` dont `decided_by_user = 0` et qu'une version plus récente exclut ensuite, par son nom ou parce qu'il vit dans le dossier de Windows (R8), n'est plus suivi : sans changer d'état, la ligne garde son jeu et ses sessions, mais l'agent ne lui ouvre plus de session.

Un programme `dismissed` ne garde que `identity` et `display_name` (FR-042) : ses sessions sont purgées à l'échéance du délai d'annulation.

(**) « Proposer de nouveau » : la ligne redevient `unrecognized`, sans jeu ni `purge_after`, et garde `decided_by_user = 1` : un catalogue qui le connaît ne la promeut pas, c'est à l'utilisateur de trancher. Elle n'a aucune session : la liste des programmes non reconnus et leur compte (`unrecognized_pending`) ne retiennent que les programmes qui ont au moins une session hors effacement, et le programme y revient donc la prochaine fois qu'il tourne, avec ce temps-là seulement.

### session

Une période continue pendant laquelle un programme suivi (jeu ou non reconnu) tourne.

| Colonne | Type | Règle |
| --- | --- | --- |
| `id` | INTEGER PK | |
| `program_id` | INTEGER NOT NULL → program.id | |
| `origin_game_id` | INTEGER NULL → game.id | jeu au moment de l'enregistrement ; NULL pour un programme non reconnu. Ne change pas lors d'une fusion, ce qui permet de la défaire (FR-025) |
| `started_at` | INTEGER NOT NULL | lancement réel (FR-005) |
| `ended_at` | INTEGER NOT NULL | fermeture, ou dernier point de contrôle tant que la session est ouverte |
| `local_date` | TEXT NOT NULL | date locale du début, `AAAA-MM-JJ` (FR-054) |
| `utc_offset_min` | INTEGER NOT NULL | décalage local au début |
| `active_ms` | INTEGER NOT NULL | temps actif (FR-050 à FR-052, FR-056) |
| `launched_ms` | INTEGER NOT NULL | temps lancé |
| `detection` | TEXT NOT NULL | origine de la détection : `launcher:<nom>`, `catalog`, `emulator`, `heuristic`, `user` |
| `precision` | TEXT NOT NULL | `full` ou `degraded` (FR-056 : sans premier plan ou sans activité) |
| `is_open` | INTEGER NOT NULL | 1 tant que le jeu tourne |
| `purge_after` | INTEGER NULL | suppression annulable en cours (FR-023) |
| `placed_ms` | INTEGER NULL | temps actif où Steam a dit dans quelle partie était le joueur ([002](../002-amis-de-jeu/data-model.md)) |

Règles :
- `0 <= active_ms <= launched_ms` et `started_at <= ended_at`. Les durées viennent d'une horloge monotone et les instants de l'horloge murale : si celle-ci recule pendant la session, `launched_ms` peut dépasser `ended_at - started_at`, et la fin n'est jamais placée avant le début.
- Une session de moins d'une minute est gardée (FR-006).
- Un jeu n'a qu'une session ouverte à la fois, même quand plusieurs de ses exécutables tournent ensemble (FR-003) : elle porte un de ces programmes (le premier vu au sondage, sans ordre garanti entre deux exécutables apparus au même sondage) et dure tant que l'un d'eux tourne. Le regroupement suit le jeu pour les stats : les programmes d'un jeu fusionné rejoignent la session du jeu qui l'absorbe, dès le sondage qui suit la fusion, et la session qu'ils avaient se clôt. Le temps d'un programme qui rejoint une session va à cette session, donc au jeu d'origine de son programme : « Séparer » rend chaque session à son jeu d'origine, exacte jusqu'à la fusion et à nouveau après la séparation, mais le temps joué ensemble entre les deux reste au jeu qui portait la session. Après une séparation, chaque jeu reprend sa propre session au sondage suivant ; celui dont le programme portait la session la garde.
- Au démarrage de l'agent, toute session `is_open = 1` est close à son `ended_at` (FR-007).
- Jeu d'une session pour les stats : `COALESCE(game.merged_into, game.id)` du jeu d'origine.

### prior_time

| Colonne | Type | Règle |
| --- | --- | --- |
| `game_id` | INTEGER → game.id | |
| `launcher` | TEXT NOT NULL | |
| `total_ms` | INTEGER NOT NULL | |
| `imported_at` | INTEGER NOT NULL | |
| | | PK (`game_id`, `launcher`) |

Jamais compté dans le calendrier ni dans les totaux par période (US 6, scénario 2) ; affiché à part dans la fiche du jeu.

### game_metadata

| Colonne | Type | Règle |
| --- | --- | --- |
| `game_id` | INTEGER PK → game.id | |
| `official_name` | TEXT NULL | |
| `cover_file` | TEXT NULL | nom du fichier dans le dossier `covers` des données (`<id du jeu>-<heure d'arrivée en ms>.jpg`, `.png` ou `.webp`) ; l'heure rend le nom unique, pour qu'un identifiant repris après « Tout effacer » ne montre pas l'image restée dans le cache de l'interface |
| `status` | TEXT NOT NULL | `fetched`, `failed` ; `unavailable` n'est plus écrit depuis la migration `0003_source_unknown` (une source qui ne connaît pas le jeu est marquée dans `game_source`) |
| `last_attempt_at` | INTEGER NOT NULL | un échec est retenté au plus une fois par jour (FR-035) |
| `cover_hue` | REAL NULL | teinte OKLCH de la jaquette, en degrés de 0 à 360 exclu (#115) ; NULL pour une jaquette neutre |
| `cover_chroma` | REAL NULL | chroma OKLCH de la jaquette ; 0 pour une jaquette neutre (grise ou illisible), NULL tant qu'elle n'a pas été lue |

La teinte de la jaquette est la couleur la plus chromatique de l'image, pondérée par la surface qu'elle couvre. L'agent la lit sur le fil de la requête, avant d'enregistrer la jaquette, et l'enregistre avec elle ; au démarrage, il lit celle des jaquettes d'une version d'avant. L'accueil la ramène à la clarté de son thème pour colorer les barres de chaque jeu (migration `0002_cover_tint`).

### setting

Réglages de l'utilisateur (clé, valeur) : accès à Internet (`internet_access`, `0` pour coupé). La langue suit le système et le démarrage automatique se lit dans le système : ni l'un ni l'autre n'est ici. **Conservés** par « Tout effacer » (FR-026).

### app_state

État interne (clé, valeur) : `autostart_registered_at` (inscription au démarrage de la session déjà faite), `prior_time_imported_at` (l'import de FR-032 n'a lieu qu'une fois, et pas après « Tout effacer »), `prior_time_pending` (launchers illisibles à l'import, relus aux démarrages suivants, jamais présente avec la marque ; « Tout effacer » la change en marque), dernière vérification de mise à jour (`update_checked_at`), ETag (`update_etag`), dernière version publiée (`update_latest`), version que l'agent a tenté d'installer de lui-même (`update_install_tried`), entrée de menu de l'AppImage déjà ajoutée (`menu_entry_added_at`). **Conservé** par « Tout effacer ». La version du schéma est à part, dans `user_version`.

## Opérations et leurs effets

| Opération | Effet immédiat | À l'échéance | Annulation |
| --- | --- | --- | --- |
| « Ce n'est pas un jeu » sur un jeu (FR-020) | programmes du jeu et des jeux fusionnés dans le sien `dismissed`, `purge_after` sur eux, sur leurs sessions, sur le jeu et sur les jeux fusionnés dans le sien ; le jeu disparaît des stats | sessions supprimées ; programmes réduits au nom ; le jeu et les jeux fusionnés dans le sien supprimés avec leurs sources, leur temps antérieur et leurs métadonnées | remettre l'état précédent, effacer `purge_after` |
| « C'est un jeu » (FR-021) | création ou rattachement d'un jeu ; les sessions du programme prennent ce jeu comme `origin_game_id` | | non concernée |
| « Pas un jeu » sur un non reconnu (FR-021) | `dismissed` + `purge_after` | sessions supprimées | comme ci-dessus |
| « Proposer de nouveau » sur un programme écarté (FR-024) | `unrecognized`, `game_id` et `purge_after` vides, `decided_by_user = 1` ; refusé pendant le délai d'annulation | | non concernée |
| Renommer (FR-022) | `custom_name` ; un nom vide le remet à NULL. Refusé pour un jeu fusionné, ou qui attend d'être effacé, y compris quand tous ses programmes sont écartés pendant leur délai : la purge l'effacerait avec eux, et le nom serait perdu | | |
| Fusionner A dans B (FR-025) | `A.merged_into = B`, et `merged_into = B` pour les jeux fusionnés dans A : une seule profondeur. Refusé depuis ou vers un jeu fusionné, ou qui attend d'être effacé (comme pour Renommer) | | « Séparer » A : `A.merged_into = NULL` ; les jeux qu'A avait absorbés restent dans B, et se séparent chacun à part. Chaque session garde son `origin_game_id` : la séparation est exacte |
| Supprimer une session (FR-023) | `purge_after` ; refusé pour une session ouverte | ligne supprimée | effacer `purge_after` |
| Supprimer un jeu (FR-026) | `purge_after` sur le jeu et les jeux fusionnés dans le sien ; leurs sessions, même ouvertes pendant le délai, sortent des stats avec eux. Refusé pour un jeu fusionné | tout supprimé, programmes compris (ils seront de nouveau détectés s'ils tournent) ; une session ouverte est abandonnée et l'agent en rouvre une, qui repart de zéro | effacer `purge_after` |
| Tout effacer (FR-026) | après confirmation : suppression de toutes les tables sauf `setting` et `app_state`, fichiers du cache de jaquettes compris | | aucune (définitif, confirmé) |

Les échéances passées pendant que l'agent était arrêté sont purgées à son démarrage.

Au démarrage aussi, les sessions closes d'un même jeu qui se chevauchent (écrites par une version d'avant « une seule session par jeu », ou amenées par un non reconnu promu jeu) ou que sépare moins de 2 minutes (le jeu relancé presque aussitôt, FR-006) sont fusionnées ; l'agent refait cette fusion pour le jeu d'une session chaque fois qu'il la clôt. La ligne qui a mesuré le plus de temps actif est gardée, du premier début à la dernière fin, à la journée de la première, précision la moins bonne. Les temps se comptent par grappe de lignes qui se chevauchent, puis s'additionnent d'une grappe à l'autre (l'écart d'une relance ne compte pas). Dans une grappe, les temps actifs s'additionnent quand le premier plan était connu (il n'appartient qu'à un programme à la fois) ; en mesure dégradée, seul le plus grand est gardé. Cette fusion regroupe par jeu d'origine, pas par jeu pour les stats : deux jeux fusionnés gardent les sessions qui se chevauchaient avant leur fusion, pour que « Séparer » rende à chacun les siennes (FR-025).

Le délai d'annulation vaut 8 secondes (au moins 8 selon le glossaire de la spec) et se règle à un seul endroit du cœur.

## Agrégats

Calculés par requêtes sur `session`, en excluant `purge_after IS NOT NULL` et les programmes qui ne sont pas `game` :

- Temps du jour et de la semaine (FR-010) : somme de `active_ms` par `local_date` ; la semaine commence au premier jour de l'OS (R9).
- Jeux les plus joués de la semaine : groupement par jeu résolu.
- Fiche (FR-011) : temps, nombre de sessions, moyenne, première et dernière `local_date`, série par jour ou par semaine.
- Comparaison de périodes (FR-012) : pour une période en cours, coupure à l'instant présent décalé d'une période ; une session qui chevauche la coupure n'est comptée que jusqu'à elle, des deux côtés. Pour cela, le temps actif d'une session est réparti linéairement sur sa durée à défaut de mieux ; si ce calcul s'avère trop grossier, la session gardera ses intervalles actifs (choix laissé à la tâche, sans changer le contrat).
- La session en cours est ajoutée par l'interface à partir de l'état en direct de l'agent, pour que les chiffres bougent sans relire la base.
