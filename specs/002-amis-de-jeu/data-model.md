# Modèle de données : Amis de jeu

Migration `0005_friends.sql`, additive. Conventions de la v1 : durées en millisecondes, jamais négatives.

## Tables

**`friend`** (entité Ami)

| Champ | Règle |
| --- | --- |
| `launcher` | `steam` |
| `external_id` | unique par launcher |
| `name` | dernier nom vu ; un nom vide ou `[unknown]` ne remplace pas le précédent, et l'identifiant sert de nom s'il n'y en a jamais eu |

**`session_friend`** (entité Présence), clé `session_id` + `friend_id`, supprimée avec la session

| Champ | Règle |
| --- | --- |
| `together_ms` | temps certain (FR-002) |
| `possible_ms` | temps possible (FR-003) |

**`session.placed_ms`** : temps actif pendant lequel Steam a dit où était l'utilisateur (FR-011), au moins : les pauses en retirent (research.md R4). `NULL` : jamais demandé. `0` : demandé, jamais dit.

## Ce que vaut un relevé

| Lui et moi | Résultat |
| --- | --- |
| même salon, ou même serveur | `together_ms` |
| serveurs connus et différents, sans salon commun | rien |
| tout le reste, dont deux salons différents quand au moins un des deux serveurs est inconnu | `possible_ms` |

Le temps actif acquis de la session depuis le relevé précédent, sans dépasser le temps écoulé entre les deux, va aux amis du relevé, si les deux sont à 150 s au plus l'un de l'autre (FR-009). Le temps d'un ami ne dépasse donc jamais le temps actif de la session. Le premier relevé d'une session n'ajoute rien.

## Opérations

| Opération | Effet |
| --- | --- |
| Supprimer une session | Ses amis sortent des écrans tout de suite, et de la base à la purge ; un ami que plus rien ne cite est oublié |
| Annuler | Tout revient |
| Relance qui rejoint une session (#110) | Les temps s'additionnent |
| Fusionner ou séparer des jeux | Rien à faire : les amis suivent les sessions |
| Tout effacer | Les deux tables sont vidées |
| Copie du build perso | `name` et `external_id` y deviennent « ami » et le numéro de la ligne, puis la copie est récrite pour n'en laisser aucun octet. Les temps restent |
