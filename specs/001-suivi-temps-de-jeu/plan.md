# Plan d'implémentation : Suivi automatique du temps de jeu

**Branche** : `001-suivi-temps-de-jeu` | **Date** : 2026-12-07 | **Spec** : [spec.md](spec.md)

**Entrée** : la spécification `specs/001-suivi-temps-de-jeu/spec.md`, la constitution 1.0.0 et le design system Cadran (`DESIGN.md`, `docs/design/`).

## Résumé

Une app de bureau en Rust qui tourne en deux processus issus d'un même exécutable. Un **agent** léger démarre à l'ouverture de session, sonde les processus du compte, reconnaît les jeux à partir des fichiers locaux des launchers et de règles explicites, mesure le temps lancé et le temps actif (premier plan et dernière action), et écrit au fil de l'eau dans une base SQLite locale. L'**interface** GPUI s'ouvre à la demande, lit la base, reçoit l'état en direct de l'agent par un socket local et lui transmet les corrections. Le réseau ne sert qu'aux jaquettes et à la vérification de mise à jour, derrière un seul interrupteur.

Les choix et leurs alternatives sont détaillés dans [research.md](research.md).

## Contexte technique

**Langage/Version** : Rust stable, édition 2024. Version minimale alignée sur celle qu'exige la version épinglée de GPUI, fixée par `rust-toolchain.toml`.

**Dépendances principales** :
- Interface : `gpui-pre` et `gpui-component`, versions épinglées (R1).
- Stockage : `rusqlite` (`bundled`), `rusqlite_migration` (R3).
- Système : `sysinfo` (R4, macOS ; Linux lit `/proc` directement) ; `windows-sys` et `winreg` ; `objc2` et `objc2-app-kit` ; `x11rb`, `wayland-client`, `zbus` (R5, R6) ; `gilrs` (manettes, macOS et Linux ; XInput direct sous Windows, R6) ; `tray-icon` (trois OS, moteur `ksni` sous Linux) et `tao` (Windows, macOS) (R10).
- Divers : `jiff` (heure locale), `keyvalues-parser` (Steam), `ureq` avec `rustls` (R11), `velopack` (R15), `interprocess` (R12), `fluent-bundle` (R13), `serde`, `serde_json`, `csv`, `dirs`.

**Stockage** : un fichier SQLite par utilisateur, mode WAL, un seul écrivain (l'agent) ; cache de jaquettes en fichiers à côté. Voir [data-model.md](data-model.md).

**Tests** : `cargo test` ; cœur piloté par scénarios avec horloge et sources factices ; catalogues sur fichiers réels anonymisés ; tests de migration ; `TestAppContext` de GPUI pour l'interface ; bancs dans `benches/` avec garde-fous par comptage.

**Plateformes cibles** : Windows 10+, macOS 13+, Linux X11 et Wayland (spec, hypothèses). CI sur les trois.

**Type de projet** : application de bureau (agent en arrière-plan + interface native).

**Objectifs de performance** : session visible moins de 30 s après le lancement (FR-005) ; accueil lisible moins de 3 s après l'ouverture (SC-005) ; agent fenêtre fermée sous 1 % d'un cœur et 50 Mo résidents en moyenne sur une heure de jeu (SC-006).

**Contraintes** : aucun droit administrateur, aucune injection ni lecture mémoire (FR-041) ; fonctionne hors ligne (FR-036, FR-037) ; au plus une minute perdue sur arrêt brutal (FR-007) ; aucune notification système (FR-043) ; aucun titre de fenêtre ni frappe lue (FR-042).

**Échelle** : un utilisateur, quelques centaines de jeux, quelques dizaines de milliers de sessions sur plusieurs années ; trois écrans principaux, les réglages et le popover.

Aucune inconnue ne reste ouverte : chaque point est tranché dans [research.md](research.md). Les vérifications qui demandent une vraie machine y sont marquées **À vérifier sur matériel** et reviennent aux tâches qui les implémentent.

## Vérification de conformité à la constitution

*Avant la phase 0, puis revue après la phase 1.*

| Principe | Comment le plan le respecte | Statut |
| --- | --- | --- |
| I. Zéro configuration | Inscription au démarrage automatique au premier lancement ; catalogues des launchers lus d'office ; aucun réglage requis pour suivre, première session sans ouvrir un réglage (SC-004) ; Wayland dégradé sans rien demander (R5) | Conforme |
| II. Détection fiable et honnête | Règles de classement explicites et testées, doute rangé dans « Programmes non reconnus » sans jamais interrompre l'utilisateur, signalé seulement dans la fenêtre (R8, FR-009) ; corrections prioritaires et mémorisées (`decided_by_user`) ; précision dégradée affichée (`precision`) | Conforme |
| III. Local et privé | Base locale, aucun compte, aucune télémétrie (FR-030) ; réseau limité aux jaquettes et aux mises à jour, requêtes sans donnée d'usage, un seul interrupteur (R11, R15) ; programme écarté réduit à son nom ; rien gardé sur les programmes ignorés | Conforme |
| IV. Passif, discret et sobre | API publiques de l'OS, pas de lecture mémoire ni d'énumération des modules (R4) ; agent sans GPUI, interface fermée = processus terminé (R2) ; budget SC-006 mesuré par banc et passages performance ; aucune notification | Conforme |
| V. Natif et multi-OS | GPUI, pas de webview ; implémentation par OS derrière les traits de [contracts/platform.md](contracts/platform.md) ; CI sur les trois OS ; écart Wayland justifié par FR-056 ; pas d'installeur macOS (R15) | Conforme, écarts documentés |
| VI. Simplicité | Trois onglets et les réglages, comme le design system ; `gpui-component` seulement pour le champ de saisie et le défilement | Conforme |
| VII. Données sacrées | Points de contrôle chaque minute ; effacements annulables par échéance persistée ; « Tout effacer » confirmé ; migrations non destructives testées ; export CSV et JSON ([contracts/export.md](contracts/export.md)) | Conforme |
| VIII. Observer, jamais restreindre | Aucune fonction d'action sur les jeux ni de limite (FR-040) ; chiffres sans jugement (règles d'écriture de `DESIGN.md`) | Conforme |
| Contraintes techniques | Rust stable, GPUI, éléments hors GPUI par API natives (icône) ; SQLite embarqué ; cœur sans interface ; code OS isolé ; dépôt public | Conforme |
| Flux de travail | Ce plan, puis `/speckit-tasks` (#4) ; détection et calcul du temps testés avant fusion, catalogues testés sur cas réels ; CI trois OS (déjà en place) | Conforme |

**Revue après la phase 1** : le modèle de données et les contrats ne changent aucun statut. Deux choix plus complexes que le minimum sont justifiés ci-dessous.

## Structure du projet

### Documentation (cette fonctionnalité)

```text
specs/001-suivi-temps-de-jeu/
├── spec.md
├── plan.md              # ce fichier
├── research.md          # phase 0
├── data-model.md        # phase 1
├── quickstart.md        # phase 1
├── contracts/           # phase 1 : platform.md, ipc.md, export.md, proxy.md, packaging.md
└── tasks.md             # phase 2 (/speckit-tasks, issue #4)
```

### Code source (racine du dépôt)

```text
Cargo.toml                 # workspace, versions épinglées
rust-toolchain.toml
crates/
├── core/                  # tdj-core : domaine pur, sans I/O
│   ├── src/classify.rs    #   règles de classement (R8)
│   ├── src/tracker.rs     #   sessions, temps actif, veille, minuit (FR-050..057)
│   ├── src/stats.rs       #   agrégats et comparaison de périodes
│   ├── src/format.rs      #   durées et nombres selon DESIGN.md
│   └── src/protocol.rs    #   messages agent ↔ interface (contracts/ipc.md)
├── store/                 # tdj-store : SQLite, migrations, requêtes, purge
├── platform/              # tdj-platform : traits de contracts/platform.md
│   └── src/{windows,macos,linux}/
├── launchers/             # tdj-launchers : un module par launcher, import du temps antérieur
├── net/                   # tdj-net : jaquettes, noms officiels, mise à jour (ureq)
├── agent/                 # tdj-agent : boucle de suivi, icône, serveur IPC
├── notices/               # tdj-notices : licences jointes à l'app installée (R15)
├── ui/                    # tdj-ui : GPUI, thème Cadran, écrans, i18n
│   ├── src/lib.rs         #   compile docs/design/theme.rs tel quel (module theme)
│   ├── assets/fonts/      #   Instrument Sans, Azeret Mono (OFL)
│   └── locales/{fr,en}/
└── app/                   # binaire `temps-de-jeu` : choisit agent ou interface
tests/fixtures/            # fichiers réels anonymisés des launchers
tests/panel/               # panel de SC-001 et corpus de SC-002 (issue #6)
benches/                   # bancs de performance (docs/perf/)
scripts/release*.sh        # construction d'une version (contracts/packaging.md)
```

**Choix de structure** : un workspace de crates séparés pour que le cœur, le stockage et les catalogues se compilent et se testent sans GPUI (tests rapides, contrainte de la constitution), et pour que le code de chaque OS reste derrière une seule frontière (`tdj-platform`). `tdj-agent` ne dépend pas de `tdj-ui`. Le binaire unique dépend des deux.

Le squelette (#5) peut commencer par `core`, `ui` et `app`, et ajouter les autres crates avec leurs premières tâches.

## Suivi de la complexité

| Choix | Pourquoi il est nécessaire | Alternative plus simple écartée parce que |
| --- | --- | --- |
| Deux processus (agent et interface) | Principe IV : le suivi tourne fenêtre fermée sans garder l'interface en mémoire ; budget SC-006 | Un seul processus GPUI garde contexte graphique et fontes même sans fenêtre : budget mémoire non garanti |
| `gpui-pre` et `gpui-component` au lieu du crate `gpui` officiel | Le champ de recherche (FR-013) et la barre de défilement dessinée par le design system | `gpui` 0.2.2 est figé depuis un an et n'a ni champ de saisie ni barre ; les écrire nous-mêmes coûte plus que la dépendance, dont le remplacement ne toucherait que `tdj-ui` |
| Pas d'installeur ni de mise à jour automatique sous macOS (principe V) | Velopack y demande un paquet signé et notarisé par un compte développeur Apple, que le projet n'a pas ; Gatekeeper bloquerait un paquet non signé | Publier un paquet non signé ferait contourner une protection du système à chaque utilisateur. L'app s'y construit depuis les sources et signale les nouvelles versions |
| Écart Wayland (premier plan inconnu) | Aucun protocole commun ne donne le premier plan ; FR-056 le prévoit | Imposer une extension GNOME ou un script KWin contredit le principe I |

## Points qui reviennent au mainteneur

Ces choix par défaut, hérités de la spec, sont appliqués par le plan et restent à confirmer :

1. Titres de fenêtres jamais lus (FR-042) : un jeu lancé dans un émulateur est compté sous le nom de l'émulateur (FR-057).
2. L'app Xbox et le Game Pass hors de la liste minimale de FR-002 (R7).
3. Publication de la première version (R15) : elle se lance à la main, les suivantes sortent seules. Signature du code sous Windows et paquet macOS restent à décider.
