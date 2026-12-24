# Contrat : version installable

Ce que publie `.github/workflows/release.yml`, construit par `scripts/release.sh`, et ce dont dépendent les copies déjà installées. Les raisons sont dans [research.md](../research.md), R15.

## Ce qui ne change plus

Une copie installée se met à jour d'après ces valeurs. En changer une la laisse sur sa version, ou en installe une seconde à côté.

| Valeur | Contenu |
| --- | --- |
| Identifiant Velopack | `Thanaen.TempsDeJeu` |
| Canaux | `win` (x64), `linux` (x86_64), `linux-arm64` |
| Adresse des paquets | `https://temps-de-jeu.thanaen.dev/updates/` ([proxy.md](proxy.md)) |
| Étiquette d'une version | `v<x.y.z>` |

Le titre « Temps de Jeu » nomme le raccourci et l'entrée des applications installées ; l'exécutable est `temps-de-jeu` (`.exe` sous Windows).

## Numéro de version

`<majeur>.<mineur>.<nombre de commits de main>`, calculé par `scripts/release-version.sh`. Les deux premiers nombres viennent de `Cargo.toml`. Le script de publication passe ce numéro à la compilation (`TDJ_VERSION`) ; sans lui, l'app porte la version de `Cargo.toml` et signale toute version publiée comme plus récente. Le build perso et une construction depuis les sources (README) le passent aussi.

## Fichiers publiés

| Fichier | Rôle |
| --- | --- |
| `TempsDeJeu-Setup.exe` | installeur Windows, sans droits administrateur |
| `TempsDeJeu-Portable.zip` | la même app sans installation, qui se met aussi à jour |
| `TempsDeJeu-x86_64.AppImage`, `TempsDeJeu-aarch64.AppImage` | app Linux |
| `*.nupkg` | paquets de mise à jour, complet et différentiel |
| `releases.<canal>.json` | liste des paquets d'un canal, que lisent les copies installées |

Une version sort pour toutes les plateformes, ou pas du tout. Elle reste un brouillon jusqu'à ce que tous ses fichiers soient envoyés. Chaque fichier a une attestation de provenance : `gh attestation verify <fichier> --repo Thanaen/temps-de-jeu`.

L'app contient aussi `LICENSE.txt`, les licences des icônes et des polices, et `THIRD-PARTY-NOTICES.txt` (`crates/notices`). Une dépendance dont la licence n'est pas admise fait échouer les tests.

## Emplacements

| Système | App | Données |
| --- | --- | --- |
| Windows | `%LOCALAPPDATA%\Thanaen.TempsDeJeu\` | `%LOCALAPPDATA%\Temps de Jeu\` |
| Linux | là où l'utilisateur a posé l'AppImage | dossier de données de l'app |

Les deux dossiers sont distincts : ni une mise à jour ni une désinstallation ne touche aux données. Sous Linux, les paquets téléchargés vont dans `updates/`, dans le dossier de données.

L'AppImage demande glibc 2.35 ou plus (Ubuntu 22.04) et les bibliothèques d'un bureau courant : fontconfig, freetype, xkbcommon, libudev, un pilote Vulkan.

## Publier

- **Première version** : lancer le workflow Release à la main, depuis l'onglet Actions. Le relais doit d'abord servir `/updates/`.
- **Ensuite** : chaque nuit, si main a changé. Le lancer à la main publie tout de suite. Dans les deux cas, la CI de ce commit doit avoir réussi.
- **Revenir en arrière** : marquer une version plus ancienne « latest » sur GitHub, sans supprimer celle qu'elle remplace. Une copie qui l'a téléchargée sans l'avoir installée ne l'installe plus, une fois sa vérification quotidienne faite. La nuit ne republie pas une version déjà publiée ; la suivante part au prochain commit de main.
- Une PR qui touche à la publication construit les paquets sans rien publier.
- Les notes viennent des fichiers de `changes/` ajoutés depuis la version précédente.

`vpk` a toujours la version de la crate `velopack` : le workflow la lit dans `Cargo.lock`.

## Essayer sans publier

Depuis un clone sans modification en cours :

```sh
FIRST_RELEASE=1 RELEASE_ANY_BRANCH=1 RELEASE_PACK_ID=Thanaen.TempsDeJeu.Essai \
  scripts/release.sh --target win-x64 /tmp/tdj-version
```

`RELEASE_PACK_ID` en fait une app à part, installée à côté de la vraie. Définir aussi `TDJ_DATA_DIR` et `TDJ_IPC_ENDPOINT` avant de lancer l'installeur ou l'app : ils gardent l'essai loin des vraies données et du démarrage automatique.
