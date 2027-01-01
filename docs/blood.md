# Écrire du Blood dans ce dépôt

Le compilateur donne les règles du langage. Son skill, `share/blood/skill/SKILL.md` dans son dossier d'installation, résume comment en écrire. `blood guide` détaille un sujet (`language`, `effects`, `ownership`, `traps`, `testing`, `ffi`, `ui`), `blood map --sig 'std.*'` cherche une fonction, `blood show NOM` la montre. Ce document ne dit que ce qui est propre à Temps de Jeu.

## Installer

La version du compilateur est celle de `toolchain` dans [`workspace.blood`](../workspace.blood).

- **Linux (Ubuntu 24.04)** : `scripts/setup-blood-linux.sh` pose Clang, wgpu-native et les bibliothèques de fenêtre, puis l'installeur officiel pose Blood. C'est ce que font la CI et Pullfrog.
- **Windows** : l'installeur officiel et LLVM. Git pour Windows 2.56 refuse la configuration que Blood lui passe (`unable to access 'NUL'`, [anomalyco/blood#13129](https://github.com/anomalyco/blood/issues/13129)) : mettre un Git plus ancien devant dans le `PATH`, par exemple MinGit 2.50.
- **macOS** 15 ou plus, sur Apple Silicon : l'installeur officiel et les outils en ligne de commande de Xcode 16.3. Lancer les tests avec `TMPDIR=/tmp blood test` : le chemin d'une socket est limité à 103 octets, et le dossier temporaire du compte est trop long.

## Boucle

```sh
blood test pkg/store       # un paquet ; sans argument, tout l'espace de travail
blood check
blood lint
blood build temps_de_jeu.main -o temps-de-jeu
```

Après un changement de manifeste : `blood pkg lock`, et le `package.lock` part dans le même commit.

## Les paquets

| Paquet | Rôle | Dépend de |
| --- | --- | --- |
| `tdj` (`pkg/core`) | vocabulaire, détection, suivi, protocole ; `caps: []` | rien |
| `tdj.store` | la base | `tdj` |
| `tdj.platform` | une couche `Live` par OS, le socket local | `tdj` |
| `tdj.launchers` | les catalogues des launchers | `tdj` |
| `tdj.net` | les requêtes vers le relais | rien |
| `tdj.update` | le contrat de Velopack : étapes de l'installeur, téléchargement, installation | `tdj.net` |
| `tdj.ui.logic` (`pkg/ui/logic`) | ce que l'interface calcule sans dessiner : textes, modèles des écrans, liaison avec l'agent | `tdj`, `tdj.platform` |
| `tdj.agent` | le processus de suivi et son icône | `tdj`, `tdj.store`, `tdj.platform`, `tdj.launchers`, `tdj.net`, `tdj.update`, `tdj.ui.logic` |
| `tdj.ui` | la fenêtre et le popover | `tdj`, `tdj.platform`, `tdj.ui.logic` |
| `tdj.ui.gallery` (`pkg/ui/gallery`) | la galerie des composants, un exécutable à part | `tdj`, `tdj.ui`, `tdj.ui.logic` |
| `tdj.notices` | les licences jointes à une version, un outil de `scripts/release.sh` | rien |
| `tdj.perso_net` (`pkg/perso-net`) | le dépôt GitHub privé du [build perso](perso.md) | `tdj.net` |
| `tdj.perso` | la mise à jour, les envois et les retours du build perso | `tdj`, `tdj.store`, `tdj.platform`, `tdj.agent`, `tdj.net`, `tdj.perso_net` |
| `temps-de-jeu` (`app`) | l'exécutable public | `tdj.agent`, `tdj.ui`, et les paquets dont il fournit les couches |
| `temps-de-jeu-perso` (`app/perso`) | l'exécutable du mainteneur | comme `temps-de-jeu`, plus `tdj.perso` et `tdj.perso_net` |

L'agent est le seul processus qui ouvre la base. L'interface lui envoie une `tdj.Query` et reçoit une `tdj.Answer` ([contracts/ipc.md](../specs/001-suivi-temps-de-jeu/contracts/ipc.md)).

## Conventions

- **Effets** : ce qui touche au système est un `service`, déclaré dans `pkg/core/platform.blood` ou dans le paquet qui le définit. La production fournit sa couche `Live`, les tests une couche factice. `provide` n'apparaît que dans `main`, dans les tests, et là où un fil se fournit ce qui ne passe pas d'un fil à l'autre.
- **Fils** : un `std.sys.Thread` n'atteint que des services partageables et sans état ; une tâche (`fork`) atteint aussi les couches à état, et reçoit par un `Channel` ce qui ne se partage pas. `std.sys.Env` et la base ne se partagent pas : la tâche se les fournit (`tdj.platform.PerThread`, par-dessus `tdj.Environment`).
- **Code propre à un OS** : dans un fichier `*_windows.blood`, `*_linux.blood` ou `*_macos.blood`. `@target(os: "windows")` se met sur une déclaration `extern` ou un test ; ailleurs, un `match std.os.target()` choisit. Les règles sans appel système restent dans un fichier commun, testé partout.
- **Chemins** : `tdj.join_path` et `tdj.parent_path` prennent le séparateur de la machine ; `std.path.join` met toujours un `/`.
- **Durées** : des millisecondes en `i64`, dans un champ `*_ms`. Instants : `tdj.Timestamp`. Jours : `tdj.Day`. Heures affichées : `tdj.WallTime`.
- **États** : une énumération plutôt que des booléens qui se contredisent. Un `match` nomme chaque variante : ajouter un cas doit faire échouer la compilation là où il compte.
- **Textes affichés** : une fonction `Texts.…` par texte, rangée par écran dans `pkg/ui/logic/text_*.blood`. Elle écrit les deux langues côte à côte, dans un `match` sur `tdj.Lang` : un texte oublié dans une langue ne compile pas.
- **Tests** : `foo_tests.blood` à côté de `foo.blood`, noms en anglais, sur ce qu'un appelant observe.
- **Commentaires** : `///` en français, pour ce que la signature ne dit pas (une contrainte, une exigence `FR-xxx`, un piège).

## Pièges

- **Arguments** : `std.os.args()` ne contient pas le nom du programme.
- **Processeur** : `blood build` vise un processeur AVX2. Pour un exécutable à distribuer, définir `BLOOD_CPU=generic`.
- **Dépendances sous Windows** : le `tar` de Git Bash fait échouer le premier `blood pkg fetch`. Mettre `/c/Windows/System32` devant dans le `PATH`.
- **SQLite sous Windows** : le pilote garde un verrou exclusif sur la base tant qu'un écrivain l'a ouverte. Aucun autre processus ne peut la lire pendant que l'agent tourne.
- **SQL** : le pilote refuse une sous-requête imbriquée dans un `UPDATE`.
