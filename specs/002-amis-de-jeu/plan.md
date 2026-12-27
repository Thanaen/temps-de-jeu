# Plan d'implémentation : Amis de jeu

**Branche** : `t3/analyse-info-joueurs-launchers` | **Date** : 2026-12-27 | **Spec** : [spec.md](spec.md)

## Résumé

Pendant une session d'un jeu Steam, l'agent demande une fois par minute au client Steam quels amis sont sur le même jeu, et dans quelle partie. Le temps va à la session, séparé en certain et possible. La fiche du jeu et l'Historique nomment les amis, l'export les contient.

## Contexte technique

| Point | Choix |
| --- | --- |
| Langage, dépendances | Rust stable ; aucune crate nouvelle (`windows-sys` gagne une fonction Cargo) |
| Source | `steamclient64.dll` du client installé ([research.md](research.md), R1) |
| Stockage | SQLite, migration `0005` ([data-model.md](data-model.md)) |
| Tests | `cargo test`, `#[gpui::test]` pour les écrans, un test ignoré contre le vrai client |
| Plateformes | relevé sous Windows, build perso ; base, export et écrans partout |
| Budget | celui de la v1 ([docs/perf/sobriete.md](../../docs/perf/sobriete.md)) : 1 % d'un cœur, 50 Mo ; un relevé par minute, mesuré dans [research.md](research.md), R3 |

## Vérification de conformité à la constitution

| Principe | État |
| --- | --- |
| I. Zéro configuration | conforme : ni réglage, ni compte, ni clé |
| II. Honnête | conforme : certain et possible séparés, l'inconnu jamais dit « seul » |
| III. Local et privé | **écart**, ci-dessous |
| IV. Passif et sobre | **écart**, ci-dessous |
| V. Multi-OS | **écart**, ci-dessous |
| VI. Simplicité | conforme : ni écran ni réglage, rien ne s'affiche sans ami vu |
| VII. Données sacrées | conforme : migration additive, export et effacement complets |
| VIII. Observer | conforme |

Revérifié après la conception : inchangé.

## Structure du projet

### Documentation (cette fonctionnalité)

```text
specs/002-amis-de-jeu/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
├── checklists/requirements.md
└── contracts/   releve.md (agent ↔ relevé), ecrans.md (textes et mise en page)
```

L'export garde un seul contrat, celui de la v1 : [export.md](../001-suivi-temps-de-jeu/contracts/export.md).

### Code source (racine du dépôt)

| Crate | Ce qui s'ajoute |
| --- | --- |
| `core` | `friends.rs` : `Place`, `Tie::between` (la règle « ensemble »), `Reading` |
| `platform` | `windows/steam.rs` : le relevé auprès de Steam |
| `store` | `migrations/0005_friends.sql`, `friends.rs`, export, copie perso sans l'identité des amis |
| `agent` | `friends.rs` : un relevé par minute dans un processus à part |
| `app` | l'argument `--steam-friends` |
| `ui` | `friends.rs` (« avec … » sur une session), `screens/game/friends.rs` (bloc « Amis ») |

La base, l'export et les écrans sont dans tous les builds. Seul le relevé dépend de `ENABLED` (build perso, Windows) : ailleurs les tables restent vides et rien ne s'affiche. Une base écrite par un build se relit donc dans l'autre.

## Suivi de la complexité

| Écart | Pourquoi | Pourquoi pas plus simple |
| --- | --- | --- |
| III : l'app retient autre chose que « actif ou inactif », et sur d'autres personnes | C'est la demande | Le strict nécessaire : amis sur le même jeu seulement, un nom et un identifiant, jamais envoyés (la copie perso les remplace par un numéro) |
| IV : l'information vient du client Steam, pas d'une interface publique de l'OS | Ni l'OS ni les fichiers de Steam ne la donnent | Limité à l'essai ; la constitution doit changer avant une version publique |
| V : Windows seulement | L'essai tourne sur la machine du mainteneur | Linux et macOS ont une bibliothèque équivalente, à essayer si l'essai est concluant |
