# Contrat : interface commune des modules propres à chaque OS

Le cœur (`tdj-core`) ne connaît que ces traits. Chaque OS les implémente dans `tdj-platform`, derrière `cfg(target_os)`. Les tests du cœur utilisent des implémentations factices pilotées par un scénario (voir [research.md](../research.md), R14).

Les signatures ci-dessous fixent la forme ; les noms exacts peuvent bouger à l'implémentation tant que le partage des responsabilités reste celui-ci.

Implémenté dans `crates/core/src/platform.rs` ; l'instant s'y appelle `Timestamp` (`crates/core/src/clock.rs`) pour ne pas se confondre avec `std::time::Instant`. L'horloge injectable y ajoute une lecture monotone, qui mesure les durées quand l'heure murale recule.

```rust
/// Instant en millisecondes UTC.
pub struct Timestamp(pub i64);

/// Ce qu'on sait d'un processus du compte courant. Rien de plus que ce
/// qu'affiche un gestionnaire de tâches (FR-041, principe IV).
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    /// Chemin de l'exécutable sur le système hôte. Pour un processus Wine
    /// ou Proton, celui de l'exécutable Windows (`…/drive_c/…/Jeu.exe`), pas
    /// celui de `wine64-preloader` : le classement (R8) en dépend.
    pub exe_path: PathBuf,
    /// Heure de création du processus, quand le système la donne : elle date
    /// le vrai début d'une session lancée entre deux sondages (FR-005).
    pub started_at: Option<Timestamp>,
    /// Linux seulement : ligne de commande du `reaper` de Steam dont descend le processus (FR-057).
    pub steam_app_id: Option<u32>,
    pub runs_under_wine: bool,
}

pub trait ProcessSource {
    /// Processus du compte courant uniquement (FR-055).
    fn snapshot(&mut self) -> Vec<ProcessInfo>;
}

pub enum Foreground {
    Process(u32),
    /// Le premier plan n'est pas un processus du compte, ou rien n'a le focus.
    Other,
    /// L'environnement ne permet pas de le savoir : FR-056.
    Unknown,
    /// Wayland (R5) : une fenêtre Wayland native a le focus, ou aucune. Les
    /// clients de XWayland (ces pids) ne l'ont pas ; les autres programmes,
    /// on ne sait pas (FR-056).
    NativeWayland { xwayland_clients: Vec<u32> },
}

pub trait ForegroundSource {
    fn current(&mut self) -> Foreground;
    /// Indice de classement (R8) : la fenêtre au premier plan couvre son écran.
    /// `None` quand on ne peut pas le savoir sans autorisation.
    fn is_fullscreen(&mut self, pid: u32) -> Option<bool>;
}

pub enum LastInput {
    At(Timestamp),
    /// Mesure refusée ou impossible : FR-056.
    Unavailable,
}

pub trait ActivitySource {
    /// Dernière action clavier, souris ou manette (FR-050, FR-051).
    /// Ne lit jamais ce qui a été tapé (FR-042).
    fn last_input(&mut self) -> LastInput;
    /// Ouvre ou ferme l'écoute des manettes (seulement pendant qu'un jeu tourne).
    fn set_gamepads_enabled(&mut self, enabled: bool);
}

pub enum PowerEvent { Suspending, Resumed }

pub trait PowerEvents {
    /// Événements reçus depuis le dernier appel. Le cœur détecte aussi les sauts d'horloge (R9).
    fn drain(&mut self) -> Vec<PowerEvent>;
}

pub enum AutostartState { Enabled, DisabledByUser, NotRegistered }

pub trait Autostart {
    fn register(&self) -> io::Result<()>;
    /// FR-016 : l'app signale une désactivation, elle ne la défait jamais.
    fn state(&self) -> AutostartState;
}

pub struct RegionalSettings {
    pub language: String,          // code BCP 47 de l'OS
    pub first_weekday: Weekday,    // FR-054
    pub reduce_motion: bool,
}

pub trait Regional {
    fn current(&self) -> RegionalSettings;
}
```

## Catalogues de launchers (`tdj-launchers`)

Indépendants de l'OS en dehors des chemins par défaut : ils ne lisent que des fichiers (et le registre sous Windows, par une petite abstraction pour les tests).

`InstalledGame` est défini dans `tdj_core::launcher`, parce que le classement (research.md R8, règle 2) le lit ; `tdj-launchers` le produit. Un catalogue ne déclare que des jeux : le catalogue Steam écarte les outils que Steam installe comme des applications (Proton, Steam Linux Runtime, Steamworks Common Redistributables) et quelques logiciels courants (SteamVR, Wallpaper Engine), par une liste d'identifiants et de préfixes de noms (`appinfo.vdf`, binaire, n'est pas lu en v1) ; « Proton » n'écarte que suivi d'un numéro de version ou du nom d'une branche ou d'un composant connu, car des jeux commencent par ce mot. Les chemins (dossiers, exécutables) sont ceux du système hôte : sous Linux, un jeu Wine se déclare par son chemin Linux, pas par `Z:\…`.

```rust
pub struct InstalledGame {
    pub launcher: Launcher,
    pub external_id: String,
    pub name: String,
    pub install_dirs: Vec<PathBuf>,
    pub executables: Vec<PathBuf>,   // quand le launcher les connaît
}

pub struct PriorPlaytime {
    pub launcher: Launcher,
    pub external_id: String,
    pub total: Duration,
}

/// `PriorPlaytime` est aussi dans `tdj_core::launcher` ; le reste est dans `tdj-launchers`.
pub enum CatalogError {
    NotInstalled,                                  // aucun dossier du launcher
    Io { path: PathBuf, source: io::Error },       // fichier illisible
    Format { path: PathBuf, message: String },     // fichier mal formé
}

pub trait LauncherCatalog {
    fn launcher(&self) -> Launcher;
    /// Erreur de lecture = launcher absent ou illisible : ignoré sans message (FR-032).
    fn installed_games(&self) -> Result<Vec<InstalledGame>, CatalogError>;
    /// Temps connu du launcher, pour l'import unique du premier lancement (FR-032).
    /// Par défaut, aucun.
    fn prior_playtime(&self) -> Result<Vec<PriorPlaytime>, CatalogError> { Ok(Vec::new()) }
}

/// Les catalogues de ce système, dans l'ordre où ils se départagent.
pub fn system_catalogs() -> Vec<Box<dyn LauncherCatalog>>;
```

`system_catalogs` rend Steam et Heroic partout, Lutris sous Linux, l'App Store sous macOS, puis sous Windows Epic, GOG, Battle.net, EA et Ubisoft Connect. Quand deux catalogues déclarent le même dossier (Ubisoft Connect inscrit aussi les jeux Ubisoft achetés sur Steam ou Epic), le classement donne le jeu au premier : les boutiques passent avant les launchers d'éditeur.

Steam (`steam.rs`) : `Steam::system()` cherche les dossiers par défaut des trois OS (sous Linux : `~/.local/share/Steam`, `~/.steam/steam`, Flatpak, Snap) ; sous Windows, il lit d'abord le dossier choisi à l'installation (`SteamPath` sous `HKCU\Software\Valve\Steam`, `steam::registered_root`).

Epic (`epic.rs`) lit les manifestes `*.item` de `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests`. GOG, Battle.net, EA et Ubisoft Connect lisent le registre à travers le trait `registry::Registry` (`SystemRegistry` sous Windows, vide ailleurs ; `testing::RegFile`, un export `.reg`, dans les tests) : chacun expose `games(&dyn Registry)` et un `CATALOG` qui n'est pas installé quand il ne trouve aucun jeu. Le détail des clés lues est dans research.md R7.

Les bibliothèques viennent de `steamapps/libraryfolders.vdf` (format actuel et ancien format), avec les chemins que Steam y écrit, puis la racine elle-même, lue même si ce fichier est absent ou abîmé ; les jeux viennent des `appmanifest_*.acf` complètement installés (bit 4 de `StateFlags`) ; une bibliothèque absente ou un manifeste illisible est sauté, et un jeu vu deux fois n'est rendu qu'une fois. Le temps connu vient de `userdata/<compte>/config/localconfig.vdf` (minutes) du compte `MostRecent` de `config/loginusers.vdf`, sur la première racine qui en a un. Seul l'objet `Software/Valve/Steam/apps` de ce fichier est lu en entier : un fichier abîmé hors de cet objet donne quand même ses temps. Il peut compter des applis qui ne sont pas des jeux, et l'import ne garde que les jeux connus.

Sous Linux, l'identifiant Steam d'un processus, natif ou Proton, se lit dans la ligne de commande du processus `reaper` dont il descend (`AppId=N` avant `--`) ; la variable `SteamAppId` n'est pas lue, il faudrait l'environnement de tous les processus. Cette lecture est dans `tdj_core::launcher` (`steam_app_id_from_cmdline`), pour que l'adaptateur Linux de `tdj-platform` remplisse `ProcessInfo::steam_app_id` sans dépendre des catalogues.

## Zone de notification

L'icône vit dans l'agent (`tray-icon` + `tao` sous Windows et macOS, `ksni` sous Linux). Le contrat se limite à :

```rust
pub enum TrayAction { OpenWindow, OpenPopover { anchor: Option<(i32, i32)> }, Quit }

pub trait TrayHost {
    /// `None` quand l'environnement n'a pas de zone de notification (FR-014).
    fn start(events: Sender<TrayAction>) -> Option<Self> where Self: Sized;
    fn set_tooltip(&mut self, text: &str);
}
```
