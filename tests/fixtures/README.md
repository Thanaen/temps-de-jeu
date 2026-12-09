# Fichiers des launchers

Fichiers au format de ceux que les launchers écrivent, pour tester leurs
catalogues (`crates/launchers/src/`) sans les launchers installés. Chaque
dossier dit d'où vient son format.

Les catalogues Windows (T026) lisent le registre au travers de
`crates/launchers/src/registry.rs`. Leurs extraits sont des exports `.reg` de
l'Éditeur du Registre (`regedit`), enregistrés en UTF-8 au lieu de l'UTF-16
de l'export d'origine. Seules les valeurs texte (`"Nom"="valeur"`) sont lues.

Comme ceux de Steam, ces fichiers sont reconstitués d'après le format public
de chaque launcher, avec des jeux, des dossiers et des identifiants fictifs.
Le premier passage sur matériel (lot L28) les remplace par des copies
anonymisées et corrige le code si le format réel diffère.

- `steam/` : voir son README.
- `epic/` : trois manifestes `*.item` : un jeu, un contenu additionnel de ce
  jeu, et Unreal Engine (catégorie `engines`) ; plus une installation
  interrompue (`bIsIncompleteInstall`).
- `gog/games.reg` : `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games`, un jeu et un
  contenu additionnel (`dependsOn`).
- `battlenet/uninstall.reg` : entrées de désinstallation de deux jeux
  (`Blizzard Uninstaller.exe --uid=…`), de l'app Battle.net et d'un
  programme sans rapport.
- `ea/uninstall.reg` : un jeu de l'app EA, l'app EA elle-même, et un jeu EA
  installé par Steam (`Steam App …`).
- `ubisoft/installs.reg` : deux jeux sous
  `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs`, l'un nommé par son
  entrée `Uplay Install <id>`, l'autre sans, nommé par son dossier.
