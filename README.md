# Temps de Jeu

Une application de bureau qui suit automatiquement le temps de jeu sur la machine et permet de consulter ses statistiques. Zéro configuration : on l'installe, on joue, elle s'occupe du reste.

- **Automatique** : reconnaît les jeux des principaux launchers, et ceux lancés sans launcher, sans rien régler.
- **Locale et privée** : les données restent sur la machine, sans compte ni télémétrie.
- **Native et multi-OS** : Windows, macOS et Linux, en Rust avec GPUI.
- **Un outil de mesure, rien d'autre** : elle observe et analyse, elle ne limite ni ne bloque rien.

## État du projet

L'app est en développement, vers la v1 ([milestone v1](https://github.com/Thanaen/temps-de-jeu/milestone/1), suivi dans l'[epic #8](https://github.com/Thanaen/temps-de-jeu/issues/8)). Aucune version n'est encore publiée.

Ce qui existe déjà :

- le suivi en arrière-plan : détection des jeux (catalogues de Steam, GOG, Epic, Battle.net, EA, Ubisoft, Lutris, Heroic, du Mac App Store, un catalogue embarqué de jeux connus et d'émulateurs, et des règles pour les jeux lancés sans launcher), mesure du temps actif, lancement au démarrage de la session ;
- l'interface : accueil, zone de notification et popover, onglet Jeux et fiche d'un jeu, Historique (vues Semaine, Mois avec son calendrier et Année, comparaison de périodes), programmes non reconnus et écartés, Réglages ;
- les corrections (renommer, fusionner, séparer, supprimer, « Ce n'est pas un jeu »), l'import du temps déjà connu des launchers, l'export CSV et JSON, « Tout effacer » ;
- les jaquettes, les noms officiels et la vérification de mise à jour, par un petit relais (`proxy/`), derrière le réglage « Accès à Internet ».

Ce qui reste pour la v1 : les vérifications sur de vrais Windows, macOS et bureaux Linux, et la mesure du panel de détection. Le mode de distribution et d'installation, hors v1, reste à décider avant la première version publique.

Le développement suit [spec-kit](https://github.com/github/spec-kit) :

- [Constitution](.specify/memory/constitution.md) : les principes du projet.
- [Spécification fonctionnelle](specs/001-suivi-temps-de-jeu/spec.md) : ce que fait l'app en v1.
- [Plan technique](specs/001-suivi-temps-de-jeu/plan.md), [tâches](specs/001-suivi-temps-de-jeu/tasks.md) et [contrats](specs/001-suivi-temps-de-jeu/contracts/).

## Construire et lancer

Il faut Rust stable ([`rust-toolchain.toml`](rust-toolchain.toml)) et, sous Linux, les paquets de développement listés dans [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

Pour essayer sans toucher à vos données, donnez à l'app un dossier jetable et un canal à part vers son agent :

```sh
export TDJ_DATA_DIR=/tmp/tdj-essai
export TDJ_IPC_ENDPOINT=/tmp/tdj-essai/temps-de-jeu.sock   # sous Windows : \\.\pipe\tdj-essai
cargo run -p temps-de-jeu            # interface (démarre l'agent s'il ne tourne pas)
cargo run -p temps-de-jeu -- --agent # agent seul, au premier plan
cargo test --workspace --locked
```

Sans ces deux variables, l'app travaille sur vos vraies données : l'interface rejoint l'agent déjà lancé, ou en démarre un qui reste en arrière-plan après la fermeture de la fenêtre et s'inscrit au démarrage de la session. Le [guide de validation](specs/001-suivi-temps-de-jeu/quickstart.md) détaille ces variables et les scénarios à rejouer sur chaque système.

## Organisation du dépôt

| Dossier | Contenu |
| --- | --- |
| `crates/core` | détection, mesure, statistiques, sans interface ni accès au système |
| `crates/store` | base SQLite locale, migrations, écritures et purge |
| `crates/platform` | ce qui touche au système : processus, premier plan, inactivité, lancement au démarrage, socket local |
| `crates/launchers` | catalogues des launchers, lus dans leurs fichiers locaux et le registre de Windows |
| `crates/agent` | le suivi en arrière-plan, sans GPUI |
| `crates/net` | requêtes Internet de l'agent, vers le relais |
| `crates/ui` | l'interface GPUI, au thème Cadran |
| `crates/app` | l'exécutable `temps-de-jeu` (interface ou agent) |
| `proxy/` | le relais Go des requêtes Internet |
| `DESIGN.md`, `docs/design/` | le design system |
| `docs/perf/`, `scripts/` | les passages performance, leurs bancs et leurs mesures |
| `changes/` | les notes de version en attente |
| `tests/` | fichiers de launchers factices et panel de détection |

### Reprendre le travail de spécification

spec-kit garde la « fonctionnalité en cours » dans un fichier local à chaque machine, qui n'est pas versionné. Après un clone, créez-le une fois, à la racine du dépôt, avant de lancer `/speckit-plan` :

```sh
echo '{"feature_directory":"specs/001-suivi-temps-de-jeu"}' > .specify/feature.json
```

Les scripts de spec-kit installés ici sont en shell : sous Windows, il faut Git Bash ou WSL.

## Licence

[MIT](LICENSE). Les polices embarquées dans `crates/ui/assets/fonts/` restent sous SIL OFL 1.1 ; leurs licences sont dans les fichiers `OFL-*.txt` du même dossier.
