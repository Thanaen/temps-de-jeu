# Plan d'implémentation : Suivi automatique du temps de jeu

**Branche** : `001-suivi-temps-de-jeu` | **Date** : 2026-12-07 | **Spec** : [spec.md](spec.md)

**Entrée** : la spécification `specs/001-suivi-temps-de-jeu/spec.md`, la constitution (1.0.0 à l'origine, 1.1.0 depuis le 2026-12-31) et le design system Cadran (`DESIGN.md`, `docs/design/`).

**Mise à jour du 2026-12-31** : l'app, écrite d'abord en Rust avec GPUI, est réécrite en Blood avec Blood UI. Ce plan décrit l'app réécrite ; [research.md](research.md) garde les choix remplacés.

## Résumé

Une app de bureau en Blood qui tourne en deux processus issus d'un même exécutable. Un **agent** léger démarre à l'ouverture de session, sonde les processus du compte, reconnaît les jeux à partir des fichiers locaux des launchers et de règles explicites, mesure le temps lancé et le temps actif (premier plan et dernière action), et écrit au fil de l'eau dans une base SQLite locale. L'**interface** Blood UI s'ouvre à la demande et passe par l'agent pour tout : un socket local porte ses lectures, l'état en direct et les corrections. Le réseau ne sert qu'aux jaquettes et à la vérification de mise à jour, derrière un seul interrupteur.

Les choix et leurs alternatives sont détaillés dans [research.md](research.md).

## Contexte technique

**Langage/Version** : Blood 0.0.28, fixé par `workspace.blood` (R1).

**Dépendances principales** :
- Fournies par Blood : interface (`ui`, `ui.app`, `motion`, `svg`, `image`), SQLite (`sql`, `sql.sqlite`), HTTP et TLS (`http`, `tls.awslc`), formats (`xml`, `yaml`, `zip`, `toml`).
- Tierce : `menubar` (zone de notification, R10).
- Système : appels directs aux interfaces de l'OS dans `tdj.platform` (R4, R5, R6, R12). Deux fichiers C y restent, pour le sélecteur de dossier de Windows et la lecture des amis du build perso.
- Outils : `vpk` pour les paquets (R15), wgpu-native sous Linux (R1).

**Stockage** : un fichier SQLite par utilisateur, mode WAL, ouvert par l'agent seul ; cache de jaquettes en fichiers à côté. Voir [data-model.md](data-model.md).

**Tests** : `blood test` ; cœur piloté par scénarios avec horloge et sources factices ; catalogues sur fichiers réels anonymisés ; tests de migration ; fenêtre sans écran pour l'interface ; bancs `scripts/bench-*.sh` et garde-fous par comptage.

**Plateformes cibles** : Windows 10+, macOS 15+ sur Apple Silicon, Linux X11 et Wayland (spec, hypothèses). CI sur les trois.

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
| IV. Passif, discret et sobre | API publiques de l'OS, pas de lecture mémoire ni d'énumération des modules (R4) ; agent sans interface, interface fermée = processus terminé (R2) ; budget SC-006 mesuré par banc et passages performance, à remesurer sur une heure de jeu avec l'app Blood avant la prochaine version ; aucune notification | Conforme |
| V. Natif et multi-OS | Blood UI, pas de webview ; implémentation par OS derrière les services de [contracts/platform.md](contracts/platform.md) ; CI sur les trois OS ; écart Wayland justifié par FR-056 ; pas d'installeur macOS (R15) | Conforme, écarts documentés |
| VI. Simplicité | Trois onglets et les réglages, comme le design system  | Conforme |
| VII. Données sacrées | Points de contrôle chaque minute ; effacements annulables par échéance persistée ; « Tout effacer » confirmé ; migrations non destructives testées ; export CSV et JSON ([contracts/export.md](contracts/export.md)) | Conforme |
| VIII. Observer, jamais restreindre | Aucune fonction d'action sur les jeux ni de limite (FR-040) ; chiffres sans jugement (règles d'écriture de `DESIGN.md`) | Conforme |
| Contraintes techniques | Blood et Blood UI ; zone de notification par `menubar` ; C aux seules frontières avec l'OS ; SQLite embarqué ; cœur sans interface ; code OS isolé ; dépôt public | Conforme |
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
workspace.blood            # paquets membres, version de Blood
package.lock               # dépendances épinglées
pkg/
├── core/                  # tdj : domaine pur, sans accès au système
│   ├── classify.blood     #   règles de classement (R8)
│   ├── tracker.blood      #   sessions, temps actif, veille, minuit (FR-050..057)
│   ├── stats.blood        #   agrégats et comparaison de périodes
│   ├── format.blood       #   durées et nombres selon DESIGN.md
│   ├── platform.blood     #   services de contracts/platform.md
│   └── protocol.blood, read.blood   # messages agent ↔ interface (contracts/ipc.md)
├── store/                 # tdj.store : SQLite, migrations, lectures, purge, export
├── platform/              # tdj.platform : les services par OS, le socket local
├── launchers/             # tdj.launchers : un fichier par launcher, import du temps antérieur
├── net/                   # tdj.net : jaquettes, noms officiels, dernière version
├── update/                # tdj.update : contrat de Velopack (R15)
├── agent/                 # tdj.agent : boucle de suivi, icône, serveur du socket
├── notices/               # tdj.notices : licences jointes à l'app installée (R15)
├── ui/                    # tdj.ui : fenêtre, popover, écrans
│   ├── logic/             #   tdj.ui.logic : textes et modèles des écrans, sans dessin
│   ├── theme/             #   theme.blood, généré depuis les maquettes
│   ├── kit/, screens/     #   composants Cadran, écrans
│   ├── gallery/           #   galerie des composants
│   └── assets/fonts/      #   Instrument Sans, Azeret Mono (OFL)
└── perso/, perso-net/     # build perso du mainteneur (docs/perso.md)
app/                       # exécutable `temps-de-jeu` : choisit agent ou interface
app/perso/                 # exécutable du build perso
tests/fixtures/            # fichiers réels anonymisés des launchers
tests/panel/               # panel de SC-001 et corpus de SC-002 (issue #6)
scripts/bench-*.sh         # bancs de performance (docs/perf/)
scripts/release*.sh        # construction d'une version (contracts/packaging.md)
```

**Choix de structure** : des paquets séparés pour que le cœur, le stockage et les catalogues se compilent et se testent sans interface (tests rapides, contrainte de la constitution), et pour que le code de chaque OS reste derrière une seule frontière (`tdj.platform`). `tdj.agent` ne dépend pas de `tdj.ui`, seulement de `tdj.ui.logic` pour les textes de son menu. L'exécutable unique dépend des deux. Le détail est dans [docs/blood.md](../../docs/blood.md).

## Suivi de la complexité

| Choix | Pourquoi il est nécessaire | Alternative plus simple écartée parce que |
| --- | --- | --- |
| Deux processus (agent et interface) | Principe IV : le suivi tourne fenêtre fermée sans garder l'interface en mémoire ; budget SC-006 | Un seul processus d'interface garde contexte graphique et fontes même sans fenêtre : budget mémoire non garanti |
| Lectures par le socket au lieu d'un accès direct de l'interface à la base (R2, R3) | Sous Windows, le pilote SQLite de Blood garde un verrou exclusif sur la base tant que l'agent l'a ouverte | Ouvrir la base dans l'interface échouerait pendant tout le suivi |
| macOS 15 et Apple Silicon au minimum (principe V) | Blood ne produit pas d'exécutable pour un macOS plus ancien ni pour un Mac Intel | Garder un second code pour ces machines doublerait le travail |
| Pas d'installeur ni de mise à jour automatique sous macOS (principe V) | Velopack y demande un paquet signé et notarisé par un compte développeur Apple, que le projet n'a pas ; Gatekeeper bloquerait un paquet non signé | Publier un paquet non signé ferait contourner une protection du système à chaque utilisateur. L'app s'y construit depuis les sources et signale les nouvelles versions |
| Écart Wayland (premier plan inconnu) | Aucun protocole commun ne donne le premier plan ; FR-056 le prévoit | Imposer une extension GNOME ou un script KWin contredit le principe I |

## Points qui reviennent au mainteneur

Ces choix par défaut, hérités de la spec, sont appliqués par le plan et restent à confirmer :

1. Titres de fenêtres jamais lus (FR-042) : un jeu lancé dans un émulateur est compté sous le nom de l'émulateur (FR-057).
2. L'app Xbox et le Game Pass hors de la liste minimale de FR-002 (R7).
3. Publication de la première version (R15) : elle se lance à la main, les suivantes sortent seules. Signature du code sous Windows et paquet macOS restent à décider.
