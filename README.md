# Temps de Jeu

Une application de bureau qui suit automatiquement le temps de jeu sur la machine et permet de consulter ses statistiques. Zéro configuration : on l'installe, on joue, elle s'occupe du reste.

- **Automatique** : reconnaît les jeux des principaux launchers, et ceux lancés sans launcher, sans rien régler.
- **Locale et privée** : les données restent sur la machine, sans compte ni télémétrie.
- **Native et multi-OS** : Windows, macOS et Linux, en [Blood](https://github.com/anomalyco/blood) avec Blood UI.
- **Un outil de mesure, rien d'autre** : elle observe et analyse, elle ne limite ni ne bloque rien.

## État du projet

L'app est en développement, vers la v1 ([milestone v1](https://source.tanstack.com/@Thanaen/temps-de-jeu/milestones/1), suivi dans l'[epic #8](https://source.tanstack.com/@Thanaen/temps-de-jeu/issues/8)). Les versions paraissent sur [TanStack Source](https://source.tanstack.com/@Thanaen/temps-de-jeu/releases), où vit le projet ; [GitHub](https://github.com/Thanaen/temps-de-jeu) n'en a qu'une copie en lecture seule.

Ce qui existe déjà :

- le suivi en arrière-plan : détection des jeux (catalogues de Steam, GOG, Epic, Battle.net, EA, Ubisoft, Lutris, Heroic, du Mac App Store, un catalogue embarqué de jeux connus et d'émulateurs, et des règles pour les jeux lancés sans launcher), mesure du temps actif, lancement au démarrage de la session ;
- l'interface : accueil, zone de notification et popover, onglet Jeux et fiche d'un jeu, Historique (vues Semaine, Mois avec son calendrier et Année, comparaison de périodes), programmes non reconnus et écartés, Réglages ;
- les corrections (renommer, fusionner, séparer, supprimer, « Ce n'est pas un jeu »), l'import du temps déjà connu des launchers, l'export CSV et JSON, « Tout effacer » ;
- les jaquettes, les noms officiels et la vérification de mise à jour, par un petit relais (`proxy/`), derrière le réglage « Accès à Internet » ;
- l'installation et les mises à jour automatiques sous Windows et Linux, avec [Velopack](https://velopack.io).

Ce qui reste pour la v1 : les vérifications sur de vrais Windows, macOS et bureaux Linux, et la mesure du panel de détection. Il n'y a pas d'installeur pour macOS : il demande un compte développeur Apple.

Le développement suit [spec-kit](https://github.com/github/spec-kit) :

- [Constitution](.specify/memory/constitution.md) : les principes du projet.
- [Spécification fonctionnelle](specs/001-suivi-temps-de-jeu/spec.md) : ce que fait l'app en v1.
- [Plan technique](specs/001-suivi-temps-de-jeu/plan.md), [tâches](specs/001-suivi-temps-de-jeu/tasks.md) et [contrats](specs/001-suivi-temps-de-jeu/contracts/).

## Installer

Sans droits administrateur :

- **Windows 10 et plus** : [`TempsDeJeu-Setup.exe`](https://source.tanstack.com/@Thanaen/temps-de-jeu/releases/latest/download/TempsDeJeu-Setup.exe). L'installeur n'est pas signé : Windows affiche un avertissement au premier lancement.
- **Linux** (glibc 2.35 et plus) : l'AppImage [x86_64](https://source.tanstack.com/@Thanaen/temps-de-jeu/releases/latest/download/TempsDeJeu-x86_64.AppImage) ou [ARM64](https://source.tanstack.com/@Thanaen/temps-de-jeu/releases/latest/download/TempsDeJeu-aarch64.AppImage), à rendre exécutable. Elle s'ajoute au menu des applications à son premier lancement.
- **macOS** 15 ou plus, sur Apple Silicon : à construire depuis les sources, avec son numéro de version (il faut les [prérequis](#construire-et-lancer), `jq` et un clone complet). Sans ce numéro, l'app se croit plus ancienne que toute version publiée :

  ```sh
  bash scripts/set-version.sh "$(bash scripts/release-version.sh)"
  blood build temps_de_jeu.main -o target/temps-de-jeu
  cp -R pkg/ui/assets/fonts target/fonts
  git restore pkg/core app
  ```

  L'app lit ses polices dans le dossier `fonts/` posé à côté de l'exécutable : déplacez les deux ensemble.

L'app se met ensuite à jour d'elle-même, jamais pendant une partie. La désinstaller garde l'historique ; pour l'effacer, utilisez d'abord « Tout effacer… » dans les Réglages. Le détail d'une version est dans [contracts/packaging.md](specs/001-suivi-temps-de-jeu/contracts/packaging.md).

## Construire et lancer

Il faut le compilateur [Blood](https://github.com/anomalyco/blood), à la version de [`workspace.blood`](workspace.blood) (0.0.28), et un compilateur C :

- **Windows** : [LLVM](https://github.com/llvm/llvm-project/releases), et un Git plus ancien que 2.56 dans le `PATH` ([pourquoi](docs/blood.md#installer)).
- **Linux** : `bash scripts/setup-blood-linux.sh`. Il installe Clang, wgpu-native et les bibliothèques de fenêtre sous Ubuntu 24.04. `bash scripts/install-blood-linux.sh` pose ensuite Blood dans `~/.blood/bin`.
- **macOS** : les outils en ligne de commande de Xcode 16.3.

Construisez depuis la racine du dépôt :

```sh
blood pkg fetch                                       # les dépendances de package.lock
blood build temps_de_jeu.main -o target/temps-de-jeu  # .exe sous Windows
blood test
```

Pour essayer sans toucher à vos données, donnez à l'app un dossier jetable et un canal à part vers son agent :

```sh
export TDJ_DATA_DIR=/tmp/tdj-essai
export TDJ_IPC_ENDPOINT=/tmp/tdj-essai/temps-de-jeu.sock   # sous Windows : '\\.\pipe\tdj-essai'
target/temps-de-jeu          # interface (démarre l'agent s'il ne tourne pas)
target/temps-de-jeu --agent  # agent seul, au premier plan
```

Lancez l'app depuis la racine du dépôt : sans dossier `fonts/` à côté de l'exécutable, elle y prend ses polices.

Sans ces deux variables, l'app travaille sur vos vraies données : l'interface rejoint l'agent déjà lancé, ou en démarre un qui reste en arrière-plan après la fermeture de la fenêtre et s'inscrit au démarrage de la session. Le [guide de validation](specs/001-suivi-temps-de-jeu/quickstart.md) détaille ces variables et les scénarios à rejouer sur chaque système.

## Organisation du dépôt

| Dossier | Contenu |
| --- | --- |
| `pkg/core` | détection, mesure, statistiques et protocole, sans interface ni accès au système |
| `pkg/store` | base SQLite locale : migrations, lectures, écritures, purge, export |
| `pkg/platform` | ce qui touche au système : processus, premier plan, inactivité, lancement au démarrage, socket local |
| `pkg/launchers` | catalogues des launchers, lus dans leurs fichiers locaux et le registre de Windows |
| `pkg/agent` | le suivi en arrière-plan et l'icône de la zone de notification |
| `pkg/net` | requêtes Internet de l'agent, vers le relais |
| `pkg/update` | installation et mises à jour, au format de Velopack |
| `pkg/ui/logic` | textes et modèles des écrans, liaison avec l'agent, sans dessin |
| `pkg/ui` | la fenêtre et le popover, au thème Cadran ; `pkg/ui/gallery` montre les composants |
| `pkg/notices` | licences des dépendances, jointes à l'app installée |
| `pkg/perso`, `pkg/perso-net` | le [build perso](docs/perso.md) du mainteneur, absent de l'app publique |
| `app/` | l'exécutable `temps-de-jeu` (interface ou agent) ; `app/perso` pour le build perso |
| `proxy/` | le relais des requêtes Internet |
| `DESIGN.md`, `docs/design/` | le design system |
| `docs/perf/`, `scripts/bench*` | les passages performance, leurs bancs et leurs mesures |
| `scripts/release*` | la construction d'une version, ses notes et sa publication |
| `.source/`, `.github/` | la CI, la publication et le miroir ([docs/forge.md](docs/forge.md)) |
| `changes/` | les notes de version, une par changement |
| `tests/` | fichiers de launchers factices et panel de détection |

### Reprendre le travail de spécification

spec-kit garde la « fonctionnalité en cours » dans un fichier local à chaque machine, qui n'est pas versionné. Après un clone, créez-le une fois, à la racine du dépôt, avant de lancer `/speckit-plan` :

```sh
echo '{"feature_directory":"specs/001-suivi-temps-de-jeu"}' > .specify/feature.json
```

Les scripts de spec-kit installés ici sont en shell : sous Windows, il faut Git Bash ou WSL.

## Licence

[MIT](LICENSE). Les polices de `pkg/ui/assets/fonts/` restent sous SIL OFL 1.1 ; leurs licences sont dans les fichiers `OFL-*.txt` du même dossier.
