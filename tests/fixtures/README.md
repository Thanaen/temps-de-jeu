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
- `gog/galaxy.sql` : table `GameTimes` de `galaxy-2.0.db` (GOG Galaxy 2.0) :
  un jeu GOG joué sur deux comptes, un jeu GOG jamais lancé, et des jeux
  d'autres boutiques reliées à Galaxy.
- `battlenet/uninstall.reg` : entrées de désinstallation de deux jeux
  (`Blizzard Uninstaller.exe --uid=…`), de l'app Battle.net et d'un
  programme sans rapport.
- `ea/uninstall.reg` : un jeu de l'app EA, l'app EA elle-même, et un jeu EA
  installé par Steam (`Steam App …`).
- `ubisoft/installs.reg` : deux jeux sous
  `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs`, l'un nommé par son
  entrée `Uplay Install <id>`, l'autre sans, nommé par son dossier.
- `lutris/` : `pga.sql`, la table `games` de `pga.db` (colonnes de
  `lutris/database/schema.py`), en SQL pour rester lisible, dont les tests
  font une base ; et `games/<configpath>.yml`, la configuration de chaque
  jeu, où Lutris écrit l'exécutable (`game: exe:`), écrite par PyYAML comme
  le fait Lutris (`safe_dump`, lignes longues repliées, accents échappés).
  Un jeu natif, un jeu Wine, un jeu désinstallé, un jeu lancé par Steam, un
  jeu ajouté à la main, un launcher Wine avec un jeu importé (même
  configuration) et un jeu installé sous son dossier, et deux jeux natifs
  dans un même dossier.
- `heroic/` : un dossier de configuration de Heroic (types de
  `src/common/types` de Heroic) : un jeu Epic et son contenu additionnel, deux
  jeux GOG dont un absent de la bibliothèque (nommé par son dossier), des
  jeux ajoutés à la main (un jeu, un jeu de navigateur, un jeu lancé par
  `flatpak`, un jeu désinstallé), et le temps joué (`store/timestamp.json`,
  en minutes), dont celui d'un jeu Amazon que le catalogue ne lit pas.
- `mac_app_store/` : deux `Info.plist`, un jeu
  (`public.app-category.puzzle-games`) et une application de bureautique ;
  les tests en font des `.app`, avec ou sans reçu `_MASReceipt`.
