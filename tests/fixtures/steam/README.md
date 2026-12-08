# Fichiers de Steam (T024)

Fichiers au format de ceux que Steam écrit, pour tester le catalogue Steam
(`crates/launchers/src/steam.rs`) sans Steam installé. Ils sont reconstitués
d'après le format public de ces fichiers (structure, clés, casse,
échappement), avec des comptes et des numéros fictifs ; ce ne sont pas encore
des copies d'une vraie installation. Le premier passage sur matériel (lot
L28) les remplace par des copies anonymisées et corrige le code si le format
réel diffère.

- `windows/libraryfolders.vdf` : format actuel (depuis 2021), deux
  bibliothèques, chemins Windows échappés (`\\`).
- `linux/libraryfolders.vdf` : format actuel sous Linux, une bibliothèque
  sur un second disque.
- `legacy-libraryfolders.vdf` : ancien format (`LibraryFolders`, chemins en
  valeurs numérotées), encore présent sur de vieilles installations.
- `appmanifest_*.acf` : un jeu natif (Hades, 1145360), un jeu lancé par
  Proton sous Linux (Elden Ring, 1245620), et trois outils que Steam
  installe comme des applications et qui ne sont pas des jeux : Proton
  Experimental (1493710), Steam Linux Runtime 3.0 « sniper » (1628350),
  Steamworks Common Redistributables (228980). Un manifeste de jeu en cours
  de téléchargement (`StateFlags` 1026, Factorio) : pas encore installé.
- `loginusers.vdf` et `localconfig.vdf` : le compte utilisé en dernier et
  son temps de jeu par appli (`Playtime`, en minutes), pour l'import unique
  du premier lancement (FR-032).
- `reaper-cmdline.txt` : la ligne de commande du processus `reaper` qui
  lance un jeu sous Linux (arguments séparés par des octets nuls dans
  `/proc/<pid>/cmdline`, ici un par ligne).
