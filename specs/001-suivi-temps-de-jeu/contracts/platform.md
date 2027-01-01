# Contrat : interface commune des modules propres à chaque OS

Le cœur (`tdj`, dans `pkg/core`) ne connaît que ces services, déclarés dans `pkg/core/platform.blood`. `tdj.platform` donne à chacun une couche `Live` par OS, dans des fichiers `*_windows.blood`, `*_linux.blood` et `*_macos.blood`. Les tests fournissent des couches factices pilotées par un scénario (`pkg/core/testing.blood`, voir [research.md](../research.md), R14).

Les signatures ci-dessous fixent la forme ; les noms exacts peuvent bouger tant que le partage des responsabilités reste celui-ci. L'instant est `Timestamp`, en millisecondes UTC. Les durées viennent d'une horloge monotone, pour rester justes quand l'heure murale recule.

```blood
/// Ce qu'on sait d'un processus du compte courant. Rien de plus que ce
/// qu'affiche un gestionnaire de tâches (FR-041, principe IV).
pub struct ProcessInfo {
    pub pid: u32
    pub parent_pid: Option<u32>
    /// Chemin de l'exécutable sur le système hôte. Pour un processus Wine
    /// ou Proton, celui de l'exécutable Windows (`…/drive_c/…/Jeu.exe`), pas
    /// celui de `wine64-preloader` : le classement (R8) en dépend.
    pub exe_path: str
    /// Heure de création du processus, quand le système la donne : elle date
    /// le vrai début d'une session lancée entre deux sondages (FR-005).
    pub started_at: Option<Timestamp>
    /// Linux seulement : ligne de commande du `reaper` de Steam dont descend le processus (FR-057).
    pub steam_app_id: Option<u32>
    pub runs_under_wine: bool
}

pub shareable service Processes {
    /// Processus du compte courant uniquement (FR-055).
    fn snapshot() -> Vec<ProcessInfo>
}

pub enum Front {
    Process(u32)
    /// Le premier plan n'est pas un processus du compte, ou rien n'a le focus.
    Other
    /// L'environnement ne permet pas de le savoir : FR-056.
    Unknown
    /// Wayland (R5) : une fenêtre Wayland native a le focus, ou aucune. Les
    /// clients de XWayland (ces pids) ne l'ont pas ; les autres programmes,
    /// on ne sait pas (FR-056).
    NativeWayland { xwayland_clients: Vec<u32> }
}

pub shareable service Foreground {
    fn current() -> Front
    /// Indice de classement (R8) : la fenêtre au premier plan couvre son écran.
    /// `None` quand on ne peut pas le savoir sans autorisation.
    fn is_fullscreen(pid: u32) -> Option<bool>
}

pub enum LastInput {
    At(Timestamp)
    /// Mesure refusée ou impossible : FR-056.
    Unavailable
}

pub shareable service Activity {
    /// Dernière action clavier, souris ou manette (FR-050, FR-051).
    /// Ne lit jamais ce qui a été tapé (FR-042).
    fn last_input() -> LastInput
    /// Ouvre ou ferme l'écoute des manettes (seulement pendant qu'un jeu tourne).
    fn set_gamepads_enabled(enabled: bool)
}

pub enum PowerEvent { Suspending, Resumed }

pub shareable service Power {
    /// Événements reçus depuis le dernier appel. Le cœur détecte aussi les sauts d'horloge (R9).
    fn drain() -> Vec<PowerEvent>
}

pub enum AutostartState { Enabled, DisabledByUser, NotRegistered }

pub shareable service Autostart {
    fn register() -> () fails { std.sys.IoError }
    /// FR-016 : l'app signale une désactivation, elle ne la défait jamais.
    fn state() -> AutostartState
}

pub enum HourCycle { H24, H12 }

pub struct RegionalSettings {
    pub language: str                       // code BCP 47 de l'OS
    pub first_weekday: std.time.Weekday     // FR-054
    pub hour_cycle: HourCycle               // « 20:12 » ou « 8:12 PM »
    pub reduce_motion: bool
}

pub shareable service Regional {
    fn current() -> RegionalSettings
}
```

## Catalogues de launchers (`tdj.launchers`)

Indépendants de l'OS en dehors des chemins par défaut : ils ne lisent que des fichiers (et le registre sous Windows, par le service `Registry`, que les tests remplacent).

`InstalledGame` et `PriorPlaytime` sont dans `pkg/core/launcher.blood`, parce que le classement (research.md R8, règle 2) et l'import les lisent ; `tdj.launchers` les produit. Un catalogue ne déclare que des jeux : le catalogue Steam écarte les outils que Steam installe comme des applications (Proton, Steam Linux Runtime, Steamworks Common Redistributables) et quelques logiciels courants (SteamVR, Wallpaper Engine), par une liste d'identifiants et de préfixes de noms (`appinfo.vdf`, binaire, n'est pas lu en v1) ; « Proton » n'écarte que suivi d'un numéro de version ou du nom d'une branche ou d'un composant connu, car des jeux commencent par ce mot. Les chemins (dossiers, exécutables) sont ceux du système hôte : sous Linux, un jeu Wine se déclare par son chemin Linux, pas par `Z:\…`.

```blood
pub struct InstalledGame {
    pub launcher: Launcher
    pub external_id: str
    pub name: str
    pub install_dirs: Vec<str>
    pub executables: Vec<str>   // quand le launcher les connaît
}

pub struct PriorPlaytime {
    pub launcher: Launcher
    pub external_id: str
    pub total_ms: i64
}

pub enum CatalogError {
    NotInstalled                           // launcher absent, ou sans aucun jeu
    Io(std.sys.IoError)                    // fichier illisible
    Format { path: str, message: str }     // fichier mal formé, ou qui change sans arrêt
}

pub shareable service Catalogs {
    /// Les launchers de ce système, dans l'ordre où ils se départagent.
    fn launchers() -> Vec<tdj.Launcher>
    /// Erreur de lecture = launcher absent ou illisible : ignoré sans message (FR-032).
    fn installed_games(launcher: tdj.Launcher) -> Vec<tdj.InstalledGame> fails { CatalogError }
    /// Temps connu du launcher, pour l'import unique du premier lancement (FR-032).
    fn prior_playtime(launcher: tdj.Launcher) -> Vec<tdj.PriorPlaytime> fails { CatalogError }
    /// La jaquette que le launcher a déjà dans son cache d'images (Lutris, Heroic).
    fn cover(launcher: tdj.Launcher, external_id: str) -> Option<str>
}
```

`launchers` rend Steam et Heroic partout, Lutris sous Linux, l'App Store sous macOS, puis sous Windows Epic, GOG, Battle.net, EA et Ubisoft Connect. Quand deux catalogues déclarent le même dossier (Ubisoft Connect inscrit aussi les jeux Ubisoft achetés sur Steam ou Epic), le classement donne le jeu au premier : les boutiques passent avant les launchers d'éditeur.

Steam (`steam.blood`) : `Steam.system()` cherche les dossiers par défaut des trois OS (sous Linux : `~/.local/share/Steam`, `~/.steam/steam`, Flatpak, Snap) ; sous Windows, il lit d'abord le dossier choisi à l'installation (`SteamPath` sous `HKCU\Software\Valve\Steam`).

Epic (`epic.blood`) lit les manifestes `*.item` de `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests`. GOG, Battle.net, EA et Ubisoft Connect lisent le registre à travers le service `Registry` (`registry.blood` : celui de la machine sous Windows, vide ailleurs, un export `.reg` dans les tests). Chacun est « non installé » quand il ne trouve aucun jeu. Le détail des clés lues est dans research.md R7.

Les bibliothèques viennent de `steamapps/libraryfolders.vdf` (format actuel et ancien format), avec les chemins que Steam y écrit, puis la racine elle-même, lue même si ce fichier est absent ou abîmé ; les jeux viennent des `appmanifest_*.acf` complètement installés (bit 4 de `StateFlags`) ; une bibliothèque absente ou un manifeste illisible est sauté, et un jeu vu deux fois n'est rendu qu'une fois. Le temps connu vient de `userdata/<compte>/config/localconfig.vdf` (minutes) du compte `MostRecent` de `config/loginusers.vdf`, sur la première racine qui en a un. Seul l'objet `Software/Valve/Steam/apps` de ce fichier est lu en entier : un fichier abîmé hors de cet objet donne quand même ses temps. Il peut compter des applis qui ne sont pas des jeux, et l'import ne garde que les jeux connus.

Sous Linux, l'identifiant Steam d'un processus, natif ou Proton, se lit dans la ligne de commande du processus `reaper` dont il descend (`AppId=N` avant `--`) ; la variable `SteamAppId` n'est pas lue, il faudrait l'environnement de tous les processus. Cette lecture est dans `pkg/core/launcher.blood` (`steam_app_id_from_cmdline`), pour que l'adaptateur Linux de `tdj.platform` remplisse `steam_app_id` sans dépendre des catalogues.

## Zone de notification

L'icône vit dans l'agent (`pkg/agent/tray.blood`), dessinée par le paquet `menubar` sur les trois OS. Le contrat se limite à :

- L'icône demande une de ces trois choses : ouvrir l'app, ouvrir le popover, quitter.
- L'agent la met à jour de l'état en direct : le jeu en cours, le temps du jour, et une couleur pendant une session (Windows et Linux).
- Sans zone de notification, le suivi continue sans icône (FR-014).
