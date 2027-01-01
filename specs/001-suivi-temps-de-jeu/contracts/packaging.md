# Contrat : version installable

Ce que publie `.source/workflows/release.ts`, construit par `scripts/release.sh`, et ce dont dépendent les copies déjà installées. Les raisons sont dans [research.md](../research.md), R15.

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

`<majeur>.<mineur>.<nombre de commits de main>`, calculé par `scripts/release-version.sh`. Les deux premiers nombres viennent de `VERSION`, dans `pkg/core/version.blood`. Une compilation Blood ne reçoit aucune valeur du dehors : `scripts/set-version.sh` écrit donc le numéro dans les sources avant `blood build`. Sans lui, l'app porte la version du dépôt et signale toute version publiée comme plus récente. Le build perso et une construction depuis les sources (README) l'écrivent aussi.

## Fichiers publiés

| Fichier | Rôle |
| --- | --- |
| `TempsDeJeu-Setup.exe` | installeur Windows, sans droits administrateur |
| `TempsDeJeu-Portable.zip` | la même app sans installation, qui se met aussi à jour ; dans un dossier protégé en écriture, les paquets et `Update.exe` vont dans `%LOCALAPPDATA%\Thanaen.TempsDeJeu`, comme le fait Velopack |
| `TempsDeJeu-x86_64.AppImage`, `TempsDeJeu-aarch64.AppImage` | app Linux |
| `*.nupkg` | paquets de mise à jour, complet et différentiel ; l'app ne télécharge que le complet |
| `releases.<canal>.json` | liste des paquets d'un canal, que lisent les copies installées |

Une version sort pour toutes les plateformes, ou pas du tout. Elle reste un brouillon jusqu'à ce que tous ses fichiers soient envoyés. TanStack Source montre l'empreinte SHA-256 de chaque fichier. Les trois dernières versions gardent leurs fichiers ; les plus anciennes, leurs notes et leur étiquette. Les fichiers des versions 0.1.119 à 0.1.159 restent aussi sur GitHub, avec leur attestation de provenance.

## Contenu d'un paquet

- L'exécutable, compilé avec `BLOOD_CPU=generic`. Sans ce réglage, il demanderait un processeur AVX2.
- `fonts/` : les polices, que l'app lit à côté de l'exécutable. Sans ce dossier, elle prend une police du système.
- Windows : `vcruntime140.dll` et `vcruntime140_1.dll`, qu'un Windows neuf n'a pas.
- Linux : wgpu-native est lié dans l'exécutable. `scripts/release.sh` échoue s'il reste une bibliothèque à part.
- `LICENSE.txt`, les licences des icônes et des polices, et `THIRD-PARTY-NOTICES.txt`, écrit par `pkg/notices`. Une dépendance dont la licence n'est pas admise fait échouer la construction.

## Fenêtre et bureau

- Windows : la fenêtre prend l'icône de l'exécutable (ressource 1).
- Linux : l'identifiant de la fenêtre est `temps-de-jeu`, tiré du titre sous Wayland et du nom de l'exécutable sous X11 (`WM_CLASS`).
- Écart sous Linux : Blood UI 0.0.28 ne sait ni donner une icône à la fenêtre (`_NET_WM_ICON`) ni changer cet identifiant, et `vpk` écrit `StartupWMClass=Thanaen.TempsDeJeu` dans l'entrée de menu. Le bureau peut donc montrer une icône générique pour la fenêtre.

## Emplacements

| Système | App | Données |
| --- | --- | --- |
| Windows | `%LOCALAPPDATA%\Thanaen.TempsDeJeu\` | `%LOCALAPPDATA%\Temps de Jeu\` |
| Linux | là où l'utilisateur a posé l'AppImage | dossier de données de l'app |

Les deux dossiers sont distincts : ni une mise à jour ni une désinstallation ne touche aux données. Sous Linux, les paquets téléchargés vont dans `updates/`, dans le dossier de données.

L'AppImage demande glibc 2.35 ou plus (Ubuntu 22.04) et les bibliothèques d'un bureau courant : wayland-client, xkbcommon, xcb, fontconfig, freetype, harfbuzz, dbus et un pilote Vulkan.

## Publier

- **Publier** : chaque nuit, si main a changé. `src workflow run release.ts` publie tout de suite. Dans les deux cas, la CI de ce commit doit avoir réussi.
- **Revenir en arrière** : marquer la version ratée comme préversion (`src release edit v<x.y.z> --prerelease`), sans la supprimer : la précédente redevient la dernière. Une copie qui l'a téléchargée sans l'avoir installée ne l'installe plus, une fois sa vérification quotidienne faite. La nuit ne republie pas une version déjà publiée ; la suivante part au prochain commit de main.
- Une PR qui touche à la publication construit les paquets sans rien publier.
- Les notes viennent des fichiers de `changes/` ajoutés depuis la version précédente.

La version de `vpk` est épinglée dans `scripts/release-files.sh` (1.2.161). L'app ne lie pas la bibliothèque de Velopack : `pkg/update` parle son contrat directement (arguments `--veloapp-*`, `releases.<canal>.json`, `Update.exe` ou `UpdateNix`). Avant de changer de version, vérifier que ce contrat tient et rejouer « Installation et mise à jour » du [guide de validation](../quickstart.md).

## Essayer sans publier

Depuis un clone sans modification en cours :

```sh
FIRST_RELEASE=1 RELEASE_ANY_BRANCH=1 RELEASE_PACK_ID=Thanaen.TempsDeJeu.Essai \
  scripts/release.sh --target win-x64 /tmp/tdj-version
```

`RELEASE_PACK_ID` en fait une app à part, installée à côté de la vraie. Définir aussi `TDJ_DATA_DIR` et `TDJ_IPC_ENDPOINT` avant de lancer l'installeur ou l'app : ils gardent l'essai loin des vraies données et du démarrage automatique.
