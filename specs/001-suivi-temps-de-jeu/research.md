# Recherche (phase 0) : Suivi automatique du temps de jeu

**Plan** : [plan.md](plan.md) · **Spec** : [spec.md](spec.md) · **Date** : 2026-12-07

Chaque section tranche une inconnue du contexte technique ou un risque listé en fin de spec. Format : décision, raisons, alternatives écartées. Les points marqués **À vérifier sur matériel** ne peuvent pas être prouvés en CI : la tâche qui les implémente les confirme sur une vraie machine et corrige ce document si besoin.

**Réécriture du 2026-12-31** : l'app, écrite d'abord en Rust avec GPUI, l'est maintenant en Blood avec Blood UI. C'est un choix du mainteneur, inscrit dans la constitution 1.1.0 : Blood d'abord. Une exigence change, la version minimale de macOS (R1) ; le reste de la spec est inchangé. Les sections touchées donnent le choix actuel, puis « Choix remplacé le 2026-12-31 » pour l'ancien. Les notes de lot (L09, T050…) datent de la version Rust ; elles sont corrigées quand le code ne les suit plus.

---

## R1. Langage et interface

**Décision** : Blood 0.0.28 et Blood UI, livrés ensemble. `workspace.blood` fixe la version. Conventions du dépôt : [docs/blood.md](../../docs/blood.md).

**Raisons** :
- Le langage, la bibliothèque standard, l'interface, le client HTTP et SQLite viennent du même dépôt et montent de version ensemble. Il reste une seule dépendance tierce à l'exécution, `menubar` (R10), en dehors des bibliothèques C que Blood UI et TLS lient.
- Blood UI couvre Windows (Direct3D 12), macOS (Metal) et Linux (Wayland et X11, wgpu), sans webview (principe V). Il expose les éléments aux lecteurs d'écran et fournit un champ de saisie.
- Les effets se déclarent dans les signatures : `tdj` (`pkg/core`) n'a aucune capacité (`caps: []`), le compilateur garantit donc que le cœur ne touche pas au système.

**Dessiné par l'app** : la barre de défilement (`pkg/ui/kit/scroll.blood`), l'infobulle (`tip.blood`), le menu (`menu.blood`) et les composants du thème Cadran, dans `pkg/ui/kit`. Les textes d'une rangée se calent sur leur ligne de base.

**macOS** : Blood demande macOS 15 et un Mac Apple Silicon. L'app Rust visait macOS 13. Les Mac Intel et les versions 13 et 14 sortent donc du périmètre.

**Risques** : Blood est en pré-version et casse la compatibilité entre deux versions. La version est épinglée, et une montée se fait dans une PR à part.

**Linux** : le rendu passe par wgpu-native, posé par `scripts/setup-blood-linux.sh` en développement et lié statiquement dans une version publiée ([contracts/packaging.md](contracts/packaging.md)). Un pilote Vulkan est nécessaire.

**Choix remplacé le 2026-12-31** : Rust avec `gpui-pre` 0.3.x (instantané de GPUI) et `gpui-component` 0.12.x, pour le champ de saisie et la barre de défilement. Le crate officiel `gpui` 0.2.2 n'avait ni l'un ni l'autre ; une dépendance git sur le dépôt de Zed aurait demandé plusieurs centaines de Mo en CI.

---

## R2. Un ou deux processus

**Décision** : un seul exécutable, deux processus.
- **L'agent** (`temps-de-jeu --agent`) démarre à l'ouverture de session. Il observe, classe, mesure, écrit en base et tient l'icône de zone de notification. Il ne charge jamais l'interface. Il est le seul processus qui ouvre la base.
- **L'interface** (`temps-de-jeu`) est lancée à la demande. Elle demande à l'agent ce qu'elle affiche ([contracts/ipc.md](contracts/ipc.md), « Lectures »), reçoit son état en direct et lui envoie les corrections. Quand la fenêtre se ferme, le processus se termine.

Ouvrir l'interface démarre l'agent s'il ne tourne pas : le suivi reprend dès que l'app est ouverte (cas limite « démarrage automatique désactivé », FR-016).

**Boucle de l'agent (L12)** : au démarrage, l'agent clôt les sessions restées ouvertes par un arrêt brutal à leur dernier point de contrôle et purge les échéances passées, puis, au tout premier lancement (pas de clé `autostart_registered_at` dans `app_state`), inscrit le démarrage automatique (de nouveau au lancement suivant si l'inscription a échoué). Ensuite, à chaque démarrage, l'inscription n'est refaite que si le démarrage automatique est encore actif, pour suivre un déplacement de l'app ; une désactivation par l'utilisateur tient (FR-016). Chaque programme est classé une fois par identité (R8) et la décision est retenue : suivi, ignoré, ou en attente. Un programme sans aucun indice n'est jamais écrit (FR-042) ; il n'est examiné de nouveau que s'il reste au moins deux minutes en plein écran au premier plan, ou quand les catalogues des launchers sont relus : toutes les 15 minutes, ou plus tôt pour un jeu tout juste installé, au plus une fois par minute : tant qu'un processus Steam porte un identifiant de jeu qu'ils ne connaissent pas (Linux), et une fois quand un programme que l'utilisateur n'a pas tranché devient non reconnu, ou apparaît sans indice dans une bibliothèque Steam (`steamapps/common`). Un jeu sans indice d'un autre launcher attend l'échéance, ou deux minutes de plein écran : le système lance trop d'autres programmes pour relire les catalogues à chacun. Quitter clôt chaque session sur sa vraie mesure, temps depuis le dernier sondage compris, ou au dernier sondage si le système sort de veille (FR-053).

**Raisons** :
- Principe IV : « Il tourne fenêtre fermée, sans garder l'interface en mémoire. » Un processus d'interface sans fenêtre garde son contexte graphique et ses fontes ; le budget SC-006 (50 Mo résidents) serait difficile à tenir et impossible à garantir dans le temps.
- Le cœur reste testable sans fenêtre (contrainte technique de la constitution) : l'agent est exactement ce cœur plus les adaptateurs OS.
- Un seul exécutable simplifie l'installation, le démarrage automatique et les mises à jour.

**Alternatives écartées** : un processus unique qui ferme ses fenêtres (budget mémoire non garanti) ; deux exécutables distincts (deux choses à installer et à garder synchrones, sans gain).

**Choix remplacé le 2026-12-31** : l'interface ouvrait la base en lecture seule. Sous Windows, le pilote SQLite de Blood (R3) garde un verrou exclusif sur la base tant qu'un écrivain l'a ouverte : un second processus ne peut pas la lire. L'agent répond donc aux lectures. Conséquence : sans agent joignable, l'interface ne peut plus lire l'historique, et le popover dit le temps du jour « non disponible ».

**Conséquence sur la zone de notification** : le popover dessiné par l'app (décision Q11) est une fenêtre de l'interface. Un clic sur l'icône lance l'interface en mode popover, placée près de l'icône. **À vérifier sur matériel** : le délai d'apparition du popover à froid. S'il dépasse ce qui est acceptable (cible : 300 ms), l'agent affiche le menu natif avec les mêmes lignes, ce que le design system autorise « là où le système l'impose ».

*Mise en œuvre (T049)* : l'agent lance `temps-de-jeu --popover --anchor x,y,l,h [--display id]` (l'icône en pixels logiques de son écran ; sous macOS, l'agent lit le cadre et l'écran du bouton de la barre de menus dans AppKit et passe l'identifiant d'écran) et lui tient l'entrée standard ouverte ; la fermer ferme le popover, d'où le second clic. Le popover écrit `shown` sur sa sortie à sa première image : l'agent mesure ainsi le délai, et deux ouvertures de suite au-delà de 300 ms, ou qui échouent, font passer le clic principal au menu natif. Le popover est retenté une heure après la dernière ouverture lente ou ratée (horloge monotone : sous macOS, la veille n'y compte pas) : la lenteur peut venir d'une sortie de veille ou d'un antivirus. Sans exécutable de l'app connu, le menu natif sert d'emblée. Encore lent, le menu natif revient pour une heure ; rapide, le compte repart de zéro. Sous macOS, le clic principal garde le menu natif tant que VoiceOver est actif. Mesuré sous Linux avec l'app Rust (Xvfb, rendu logiciel, build de production) : 140 à 236 ms ; à refaire avec l'app Blood (`scripts/bench-popover.sh`). Reste à mesurer sur un vrai Windows et un vrai Mac ; le repli se déclenche seul s'il le faut.

---

## R3. Stockage local

**Décision** : SQLite par le pilote de Blood (`sql.sqlite`, une réécriture de SQLite en Blood au même format de fichier), mode WAL, `synchronous=FULL` et `fullfsync` (#77), revérifiés au début de chaque écriture. Migrations versionnées par `user_version`, écrites dans `pkg/store/migrations/` et listées dans `MIGRATIONS` (`pkg/store/database.blood`). Un seul processus ouvre la base : l'agent. Une base d'une version plus récente de l'app est refusée, pas modifiée.

- La session en cours est réécrite toutes les 60 secondes (point de contrôle) : un arrêt brutal perd au plus une minute (FR-007). Chaque commit est forcé sur le disque (`fsync` du journal, `F_FULLFSYNC` sous macOS), ce qui couvre aussi la coupure de courant, à condition que le disque honore les demandes de vidage de son cache. Avec `synchronous=NORMAL`, rien ne forçait un commit sur le disque avant le recopiage du journal dans la base. Au démarrage, toute session restée ouverte est close à son dernier point de contrôle.
- Les effacements annulables (FR-020, FR-021, FR-023, FR-026) marquent les lignes d'une échéance `purge_after` (au moins 8 secondes). Les statistiques ignorent aussitôt ces lignes ; l'agent purge à l'échéance, et aussi à son démarrage pour les échéances passées pendant qu'il était arrêté. Une annulation efface l'échéance. L'état survit à un crash.
- Migrations jamais destructives (principe VII) : on ajoute, on copie, on ne supprime une colonne qu'après une version qui ne la lit plus. Chaque migration a un test qui part d'une base de la version précédente, et une copie figée de son SQL dans `pkg/store/testdata/migrations/`. Une base écrite par l'app Rust s'ouvre telle quelle : le schéma n'a pas changé.

**Raisons** : stockage sans serveur (contrainte de la constitution), transactions sûres en cas de coupure, requêtes d'agrégats simples pour l'accueil et l'historique, outil d'inspection universel pour l'utilisateur qui veut ses données.

**Alternatives écartées** : fichiers JSON ou journal ajouté au fil de l'eau (agrégats à recoder, corruption partielle à gérer) ; `redb` ou `sled` (pas de requêtes, moins d'outillage) ; `sqlx` (asynchrone, inutile ici).

**Choix remplacé le 2026-12-31** : `rusqlite` (`bundled`) et `rusqlite_migration`, l'interface ouvrant la base en lecture seule. Remplacé avec le langage (R1). La migration 3 est réécrite sans sous-requête imbriquée, que le pilote de Blood refuse ; son effet est le même.

Emplacement : répertoire de données de l'utilisateur (`%LOCALAPPDATA%\Temps de Jeu`, `~/Library/Application Support/Temps de Jeu`, `$XDG_DATA_HOME/temps-de-jeu`), calculé par `pkg/platform/paths.blood`.

---

## R4. Observer les processus

**Décision** : sondage périodique de la liste des processus du compte courant, derrière le service `Processes` (voir [contracts/platform.md](contracts/platform.md)) : Toolhelp sous Windows, `/proc` sous Linux, `libproc` sous macOS. Intervalle : 5 secondes quand un jeu ou un programme non reconnu tourne, 10 secondes sinon.

- FR-005 (30 secondes au plus) est tenu avec de la marge.
- FR-055 : seuls les processus dont l'utilisateur est celui de l'agent sont retenus.
- FR-041 et principe IV : on ne demande au système que ce qu'affiche un gestionnaire de tâches (chemin de l'exécutable, parent, ligne de commande sous Linux). Aucun accès à la mémoire d'un processus, aucune énumération de ses modules chargés (sous Windows, cela demanderait un droit de lecture mémoire qu'un anti-triche peut remarquer).

**Alternatives écartées** : événements de création de processus (ETW ou WMI sous Windows demandent souvent des droits élevés ; le connecteur netlink de Linux demande `CAP_NET_ADMIN`) ; notifications `NSWorkspace` seules sous macOS (ne voient que les apps graphiques empaquetées).

**Note Linux (L11)** : la liste vient de `/proc` (voir la note de performance plus bas), et l'agent ne lit la ligne de commande (`/proc/<pid>/cmdline`) que de deux sortes de processus, une fois chacun. Un processus Wine ou Proton a pour exécutable le chargeur de Wine (`wine64-preloader`, `wine`) ; Wine écrit dans sa ligne de commande le chemin du programme : un chemin Windows (`Z:\…\Jeu.exe`), que l'agent convertit en chemin de l'hôte par le lien `dosdevices` du préfixe (variable `WINEPREFIX` de ce processus, seule variable lue, `~/.wine` à défaut), ou déjà un chemin de l'hôte (`/home/…/Jeu.exe`, jeux lancés par Lutris). Le chemin est relu au sondage suivant tant que Wine n'a pas encore réécrit la ligne de commande. Limite connue : l'exécutable d'un processus qui fait un `exec` après sa première apparition n'est pas relu. Le processus `reaper` de Steam porte `AppId=…` dans sa ligne de commande ; ses descendants, jeu natif ou Proton, reçoivent cet identifiant. La variable `SteamAppId` n'est pas lue : il faudrait l'environnement de tous les processus.

**Note Windows (L09)** : ouvrir un processus avec `PROCESS_VM_READ` pour lire son chemin dans sa mémoire (`GetModuleFileNameExW`) est exclu ; un jeu lancé en administrateur ou protégé par un anti-triche n'aurait alors pas de chemin. L'adaptateur Windows liste les processus par Toolhelp et n'ouvre chacun qu'avec `PROCESS_QUERY_LIMITED_INFORMATION` (chemin par `QueryFullProcessImageNameW`, création par `GetProcessTimes`, compte par le jeton) ; un processus n'est ouvert qu'une fois, à sa première apparition. Un jeu lancé en administrateur protège son jeton : son compte est illisible. Il est adopté si son parent est à nous et a été créé avant lui (le launcher qui l'a lancé), et le reste jusqu'à sa fin, même si ce parent s'arrête. La condition d'âge écarte les pid réutilisés : Windows garde le pid d'un parent mort (celui de `winlogon` est un `smss` disparu au démarrage), et un de nos processus peut le reprendre plus tard. Limite : un jeu élevé dont le lanceur s'arrête avant le sondage suivant (5 s) n'est pas relié ; à vérifier sur matériel (T031).

**Choix remplacé le 2026-12-31** : `sysinfo` sous macOS. `libproc` donne la même chose par un appel direct : exécutable, parent, heure de création.

Le sondage est le premier secteur des passages performance. **Note de performance (Linux)** : la première version, avec `sysinfo`, relisait à chaque sondage le dossier, `stat` et `status` de chaque processus de la machine, une quinzaine d'appels système par processus. L'adaptateur lit maintenant `/proc` lui-même : la liste du dossier à chaque sondage, et un processus seulement à sa première apparition (compte, exécutable, parent, création). L'inode de `/proc/<pid>`, donné par la liste, signale un pid réutilisé (il change aussi, plus rarement, quand le noyau vide son cache : le processus est relu). Un processus du compte dont l'exécutable est illisible (zombie) est relu à chaque sondage. Le parent est celui de la première apparition ; l'identifiant Steam trouvé alors est gardé. Mesures dans `docs/perf/boucle-de-suivi.md`. Sous Windows, l'adaptateur n'ouvre déjà chaque processus qu'une fois ; sous macOS, `libproc` reste à mesurer.

---

## R5. Premier plan

**Décision** : un service `Foreground` par environnement, qui ne renvoie que l'identifiant du processus au premier plan, jamais un titre (FR-042).

| Environnement | Moyen | Remarque |
| --- | --- | --- |
| Windows | `GetForegroundWindow` puis `GetWindowThreadProcessId` | Lu à chaque tick (voir la note Windows ci-dessous) |
| macOS | `NSWorkspace.frontmostApplication` et la notification `didActivateApplication` | Sans autorisation particulière |
| Linux X11 | propriété `_NET_ACTIVE_WINDOW` de la racine, puis pid du client par X-Resource, `_NET_WM_PID` à défaut | Lu à chaque tick (voir la note Linux ci-dessous) |
| Linux Wayland | XWayland, comme sous X11, pour ses propres fenêtres | Mode dégradé de FR-056 pour les jeux Wayland natifs seulement |

Sous Wayland, il n'existe pas de protocole standard qui donne le processus au premier plan à une app ordinaire ; GNOME n'en expose aucun sans extension. XWayland, lui, tient `_NET_ACTIVE_WINDOW` à jour pour ses fenêtres, celles de la plupart des jeux (Proton compris). Quand une fenêtre XWayland a le focus, le premier plan est connu pour tous les programmes. Sinon (`Front.NativeWayland`), les clients de XWayland, listés par X-Resource, savent qu'ils ne l'ont pas ; pour un jeu Wayland natif, la v1 applique FR-056 : temps actif = temps lancé hors périodes d'inactivité, FR-052 ne s'applique pas, et l'app affiche « Mesure moins fine sur ce système » tant qu'un tel programme tourne.

**Vérifié (T035)** sous Mutter 46 (GNOME), en session sans écran : `_NET_ACTIVE_WINDOW` désigne la fenêtre XWayland activée, et passe à « aucune » dès qu'une fenêtre Wayland native prend le focus ; il ne garde jamais une fenêtre qui n'a plus le focus. KWin n'a pas pu tourner sans carte graphique : à vérifier sur matériel (T035a). Quand `_NET_ACTIVE_WINDOW` est absent (et non 0), aucun client n'est sûr d'être en arrière-plan : premier plan `NativeWayland` sans client, donc inconnu pour tous. C'est le cas sous Mutter tant qu'aucune fenêtre XWayland n'a eu le focus (le jeu qui vient de faire démarrer XWayland en particulier), et sous un gestionnaire de fenêtres qui ne publie pas la propriété : ses jeux ne sont jamais vus au premier plan et restent en mesure dégradée.

**Jeu qui démarre** : un jeu XWayland n'est client de XWayland qu'une fois sa fenêtre ouverte. Lancé depuis une fenêtre Wayland native (Lutris, le bureau), ses premiers sondages ne savent pas s'il a le premier plan, et ce temps compte. Ce temps de chargement compte donc comme actif, alors que sous X11 il ne compterait pas. La précision d'une session n'est pas dégradée par ces sondages si le programme devient ensuite client de XWayland (`Front.shows`) ; un premier plan illisible (`Front.Unknown`, serveur perdu) la dégrade toujours.

**Limites connues** : X-Resource liste des connexions, pas des fenêtres. Un programme qui aurait une fenêtre Wayland native et une connexion X serait vu en arrière-plan quand sa fenêtre native a le focus. Avec `autoclose-xwayland`, XWayland peut s'arrêter entre la lecture de `/proc` et la connexion, qui le relance alors.

**XWayland à la demande** : GNOME ne lance XWayland qu'à la connexion du premier client X, et une connexion ouverte le garde en vie. L'agent ne se connecte donc que si un processus `Xwayland` de son compte sert déjà son `DISPLAY` (ligne de commande lue dans `/proc` à chaque sondage, tant que la connexion n'est pas ouverte ; le XWayland de gamescope sert un autre écran). Sans lui, aucune fenêtre X n'existe : premier plan `NativeWayland` sans client. Une fois ouverte, la connexion garde XWayland en vie, ce qui empêche la fermeture automatique de Mutter (`autoclose-xwayland`, expérimentale).

**Alternatives écartées** : scripts KWin ou extension GNOME (spécifiques à un bureau, installation à faire par l'utilisateur, contraire au principe I) ; protocole wlroots `foreign-toplevel` (sway et Hyprland seulement, sans identifiant de processus).

**Note Windows (L09)** : le service `Foreground` est lu par le cœur à chaque tick ; `GetForegroundWindow` y répond en un appel, sans thread ni boucle de messages. `SetWinEventHook` n'apporterait rien tant que l'agent sonde ; il reste l'option si l'agent devient piloté par les événements.

**Note macOS (L10)** : `NSWorkspace` met `frontmostApplication` à jour et envoie ses notifications (veille, réveil) par la boucle d'événements du fil principal. L'agent la sert donc sur son fil principal, qui tient aussi l'icône de la barre des menus (R10) : le suivi vit dans une autre tâche, et sonne quand l'icône change (`pkg/platform/bell_macos.blood`).

**Note Linux (L11)** : l'app parle elle-même le protocole X11 (`pkg/platform/x11_linux.blood`). Comme sous Windows, la fenêtre active est lue à chaque tick (deux allers-retours avec le serveur X) plutôt que suivie par `PropertyNotify`, qui demanderait un fil de plus. Une fenêtre fermée entre les deux lectures compte comme « rien au premier plan » ; un serveur X perdu, comme « inconnu », et la connexion est rouverte au tick suivant. Le pid vient d'abord du serveur X (extension X-Resource, `LocalClientPID`, lu par `SO_PEERCRED`) : `_NET_WM_PID` est le `getpid()` du client, faux pour un jeu dans un espace de noms de pid (Steam ou un jeu en Flatpak). `_NET_WM_PID` ne sert que pour un client distant ou un serveur sans X-Resource 1.2. Sous Wine, la fenêtre appartient au processus du jeu, celui dont R4 remplace le chemin par l'exécutable Windows. Sous Wayland, la même lecture vaut pour les fenêtres XWayland (voir plus haut).

**Plein écran** : sous Windows, comparer le rectangle de la fenêtre au premier plan avec celui de son écran (géométrie, pas contenu) sert d'indice pour classer un programme inconnu (R8). Sous X11, l'indice est l'état `_NET_WM_STATE_FULLSCREEN` de la fenêtre, que posent SDL, Wine et la plupart des moteurs ; une fenêtre sans bordure à la taille de l'écran qui ne le pose pas n'est pas vue comme plein écran. Pas d'indice de ce type sous macOS (il faudrait l'autorisation d'accessibilité).

---

## R6. Activité de l'utilisateur

**Décision** : un service `Activity` qui donne l'instant de la dernière action, sans jamais lire ce qui a été tapé (FR-042). Le seuil de 5 minutes et l'arrêt à la dernière action (FR-050) sont calculés dans le cœur.

| Environnement | Clavier et souris | Manette (FR-051) |
| --- | --- | --- |
| Windows | `GetLastInputInfo` | XInput : `XInputGetState`, numéro d'état lu à chaque tick |
| macOS | `CGEventSourceSecondsSinceLastEventType` (état combiné du système) | GameController : `lastEventTimestamp` de chaque manette, lu à chaque tick |
| Linux X11 | extension XScreenSaver | evdev, lu à chaque tick |
| Linux Wayland | protocole `ext-idle-notify-v1` version 2 (KWin, Hyprland, niri…), sinon D-Bus `org.gnome.Mutter.IdleMonitor.GetIdletime` (GNOME), sinon `org.freedesktop.ScreenSaver.GetSessionIdleTime` (KDE plus ancien) | evdev, lu à chaque tick |

L'agent n'ouvre les manettes que pendant qu'un jeu tourne, pour ne pas réveiller le processus le reste du temps.

**Note macOS (L10)** : GameController donne l'heure du dernier événement de chaque manette. L'agent la lit à chaque tick et n'a besoin d'aucun fil. L'écoute en arrière-plan n'est demandée que pendant un jeu. Si macOS refuse l'accès aux manettes, le clavier et la souris restent comptés (à vérifier sur matériel, T033).

**Note Linux (L11)** :
- `ext-idle-notify-v1` : seule la notification « entrée seule » de la version 2 (`get_input_idle_notification`) est utilisée. Celle de la version 1 respecte les inhibitions de mise en veille, que tout jeu pose : elle ne verrait jamais d'inactivité pendant une partie. Un compositeur qui n'a que la version 1 passe aux sources suivantes, ou à FR-056. Le compositeur n'annonce que « inactif depuis 10 s » puis « de nouveau actif » ; l'agent lit ces annonces sans attendre à chaque tick. Quand il lit « inactif », il date la dernière action de 10 s avant ce tick : l'erreur, au plus un intervalle de sondage, va dans le sens du temps actif.
- KDE rend `GetSessionIdleTime` en millisecondes, contrairement à la spécification ; c'est devenu la norme de fait (bogue KDE 313571, fermé sans correction).
- **Limite sous X11** : la bibliothèque SDL, qu'utilisent beaucoup de jeux, appelle `XResetScreenSaver` toutes les 30 s pour empêcher la mise en veille de l'écran. Vérifié sous Xvfb : l'appel remet à zéro l'inactivité de l'extension XScreenSaver comme tous les compteurs `IDLETIME` de XSync. Un tel jeu laissé ouvert sans y toucher compte donc comme actif sous X11. Le seul moyen d'y échapper serait d'écouter les événements bruts de XInput 2 ; ceux du clavier sont exclus (ce serait lire les frappes, FR-042), ceux de la souris seuls compteraient comme inactive une partie jouée au clavier. À trancher après mesure sur matériel (T035). Windows, macOS et les compositeurs Wayland ne sont pas touchés : SDL y passe par une inhibition, pas par une fausse action.
- Les manettes se lisent par evdev (`/dev/input`, ouvert à la personne connectée par la règle `uaccess` de systemd), sans `libudev` ni fil à part : à chaque tick, l'agent regarde ce qui a bougé depuis le précédent. Une zone morte ignore un stick qui dérive.

**Choix remplacé le 2026-12-31** : `gilrs` sous macOS et Linux. Il tenait un fil d'écoute pour toute la vie de l'agent, et demandait `libudev` sous Linux.

**Heure de la dernière action** : la plupart des systèmes donnent une durée d'inactivité, et non l'heure de l'action. Recalculée à chaque lecture, cette heure tremble de quelques millisecondes ; le suivi ne compte une nouvelle action qu'au-delà d'une seconde d'écart (`ACTION_JITTER_MS`). Sous Windows, l'adaptateur garde en plus l'heure calculée tant que `GetLastInputInfo` rend la même action.

**Note Windows (L09)** : XInput est lu sans fil à part, qui réveillerait l'agent en continu. L'agent lit à chaque tick le numéro d'état (`dwPacketNumber`) des quatre emplacements XInput : un numéro qui change est une action, datée au tick (5 s au plus de retard, sans effet sur le seuil de 5 minutes). Aucun bouton ni axe n'est lu (FR-042). Limite : une manette qui n'est pas vue comme XInput par le système (DualSense sans pilote ni Steam Input au niveau système) n'est pas comptée ; le clavier et la souris le restent. À vérifier sur matériel (T031), avec une manette dont le stick dérive : chaque micro-mouvement change le numéro d'état.

**À vérifier sur matériel** : que XInput voit bien la manette quand l'agent est en arrière-plan ; que macOS ne demande pas l'autorisation « Surveillance de l'entrée » pour lire une manette (si oui, refus géré par FR-056) ; que `/dev/input/event*` est lisible pour une manette sur les distributions courantes (règles `uaccess` de systemd).

---

## R7. Reconnaître les jeux des launchers

**Décision** : un catalogue par launcher (service `Catalogs`), qui lit des fichiers locaux et renvoie la liste des jeux installés : identifiant chez le launcher, nom, dossiers d'installation, exécutables connus. Un processus dont l'exécutable est sous un dossier d'installation connu est un jeu (FR-002). Un même titre vu par deux launchers est regroupé par son identifiant de magasin quand il existe, sinon par nom normalisé (FR-003).

| Launcher | Source locale |
| --- | --- |
| Steam (Windows, Linux, macOS) | `steamapps/libraryfolders.vdf` puis `appmanifest_*.acf` de chaque bibliothèque (nom, `installdir`) ; sous Linux, le processus parent `reaper SteamLaunch AppId=…` donne l'identifiant, Proton compris (FR-057) |
| Epic | manifestes JSON `*.item` de `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests` (`DisplayName`, `InstallLocation`, `LaunchExecutable`) |
| GOG | registre `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>` (nom, exécutable, dossier) |
| Battle.net, EA, Ubisoft | entrées de désinstallation du registre filtrées par éditeur, et, pour Ubisoft, `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>` |
| Lutris | base SQLite `~/.local/share/lutris/pga.db` (table `games`) |
| Heroic | `~/.config/heroic/` : `legendaryConfig/legendary/installed.json`, `gog_store/installed.json`, `sideload_apps/library.json` |
| App Store (macOS) | applications avec un reçu `_MASReceipt` et la catégorie `public.app-category.*-games` ou `public.app-category.games` dans `Info.plist` |

Formats VDF et plist lus par `pkg/launchers/vdf.blood` et `plist.blood` ; YAML, XML et SQLite par les paquets de Blood.

**Choix remplacé le 2026-12-31** : `keyvalues-parser`, `serde_norway` et `plist`, remplacés avec le langage (R1).

Chaque catalogue est testé avec des fichiers réels anonymisés versionnés dans `tests/fixtures/<launcher>/` (flux de travail de la constitution).

**À vérifier sur matériel** : l'emplacement exact des données des launchers EA et Battle.net, qui changent souvent ; à défaut, ils tombent dans les règles générales (R8) et le panel de SC-001 le mesurera.

*Mise en œuvre (T026, T027)* : le registre passe par `pkg/launchers/registry.blood` (`HKLM\…`, `HKCU\…`, valeurs texte ; vide hors Windows ; un export `.reg` dans les tests). Battle.net : entrées de désinstallation retirées par `Blizzard Uninstaller.exe`, identifiant tiré de `--uid=`. EA : entrées d'éditeur « Electronic Arts », sauf l'app EA elle-même et les jeux EA installés par Steam (`Steam App <id>`, `steam://`). Ubisoft : nom tiré de l'entrée `Uplay Install <id>`, à défaut du dossier. Epic : les contenus additionnels, les installations interrompues et ce qui n'est pas de catégorie `games` (Unreal Engine) sont écartés. GOG : les entrées qui dépendent d'un autre jeu (`dependsOn`) sont écartées. Steam et GOG Galaxy connaissent en local le temps déjà joué. Le temps de GOG Galaxy se lit dans `%ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db`, table `GameTimes` (`releaseKey`, `minutesInGame`, une ligne par compte) : seules les clés `gog_<id>` sont gardées, les jeux des boutiques reliées à Galaxy venant de leur propre launcher. Sous Windows, Steam se cherche d'abord dans `HKCU\Software\Valve\Steam\SteamPath`. Ubisoft Connect inscrit aussi les jeux Ubisoft achetés sur Steam ou Epic, dans leur dossier : quand deux launchers déclarent le même dossier, le premier catalogue l'emporte (Steam, Epic, GOG, Battle.net, EA, Ubisoft), et la règle 2 de R8 garde ainsi le jeu à la boutique qui l'a vendu. Les formats sont reconstitués d'après leur description publique : T075a les vérifie sur un vrai Windows.

*Mise en œuvre (T028, T029)* : Lutris (Linux) se lit dans `pga.db`, en lecture seule (`installed = 1`, temps en heures dans `playtime`), base du système puis de Flatpak (`~/.var/app/net.lutris.Lutris/`). Lutris n'écrit pas la colonne `executable` : l'exécutable vient de `games/<configpath>.yml` (`game: exe:`, absolu ou relatif à `directory`), dans le dossier de configuration de Lutris ou, à défaut, dans son dossier de données. La configuration est lue avec un vrai lecteur YAML : PyYAML replie les lignes longues et échappe les accents. Un jeu Wine ne déclare que son exécutable : son dossier est un préfixe que partagent un launcher installé par Lutris et ses jeux, et le dossier du launcher contient souvent ces jeux (Ubisoft Connect, Steam pour Windows). Un exécutable ou un dossier que deux jeux déclarent n'est à aucun : les jeux importés d'un launcher reprennent sa configuration, donc son exécutable. Les jeux que Lutris lance par Steam (`runner = 'steam'`) restent à Steam. Heroic (trois OS, dossier de configuration du système, plus Flatpak sous Linux) : Epic par `legendaryConfig/legendary/installed.json` (`executable` relatif à `install_path`, contenus additionnels `is_dlc` écartés), GOG par `gog_store/installed.json` avec les noms de `store_cache/gog_library.json` (à défaut, le dossier), jeux ajoutés à la main par `sideload_apps/library.json`, dont seul l'exécutable (ou le paquet `.app` sous macOS) est déclaré (Heroic leur donne pour dossier celui de l'exécutable, `/usr/bin` pour un jeu de la distribution) ; temps en minutes dans `store/timestamp.json` (`totalPlayed`), importé pour ces jeux seulement (le fichier compte aussi Amazon, itch.io et le lanceur Steam de Heroic). Un exécutable qui en lance un autre (`flatpak`, `wine`, un shell) n'est jamais déclaré. Les jeux Amazon de Heroic (Nile) ne sont pas lus : `Launcher` n'a pas de valeur pour eux. App Store (macOS) : les `.app` de `/Applications` avec un reçu `Contents/_MASReceipt/receipt` et une catégorie de jeu dans `Info.plist` (XML ou binaire) ; identifiant = `CFBundleIdentifier`, nom = `CFBundleDisplayName` puis `CFBundleName`. Ordre de `Catalogs.launchers` : Steam, Heroic, puis Lutris ou l'App Store, puis les launchers Windows. Formats reconstitués d'après le code source de Lutris et de Heroic : T075a les vérifie sur matériel (les applis iPhone et iPad des Mac Apple Silicon, rangées autrement, sont sans doute manquées).

*Mise en œuvre (T068, T069)* : l'import du temps antérieur (FR-032) a lieu au démarrage de l'agent tant que `app_state.prior_time_imported_at` est absent : une installation d'avant cet import le fait donc à son prochain démarrage. Seuls les jeux installés sont repris (leur nom vient du catalogue ; le temps d'une appli Steam qui n'est pas un jeu reste dehors). Les temps d'un même jeu chez un même launcher s'additionnent. Tout s'écrit en une transaction avec la marque. Le total d'un launcher compte aussi les heures que Temps de Jeu a déjà mesurées (installation d'avant l'import) : le temps lancé des sessions de ce jeu détectées par ce launcher en est retiré, ainsi que, quand ce launcher est le seul du jeu (le catalogue, un émulateur ou l'ajout à la main n'en sont pas), celui des sessions d'un programme que ce launcher ne déclarait pas : vu avant que le jeu soit reconnu (`heuristic`), reconnu par le catalogue embarqué (`catalog`) ou tranché par l'utilisateur (`user`). Les sessions d'un émulateur restent. Limites admises : avec deux launchers, rien ne dit lequel a compté ces sessions, et elles restent ; une copie du jeu lancée hors de son launcher (sans DRM, par exemple) est retirée du total du launcher, qui ne l'a pas comptée. Un launcher installé mais illisible au moment de l'import (base verrouillée pendant qu'il tourne, par exemple) est noté dans `app_state.prior_time_pending` : la marque attend, et les démarrages suivants ne relisent que lui, jusqu'à ce qu'il soit lu (un fichier abîmé pour de bon est donc relu à chaque démarrage). Lutris attend de même tant qu'une de ses deux installations (système, Flatpak) est illisible, même si l'autre se lit ; ses jeux, eux, restent reconnus. Limite admise : si l'une est abîmée pour de bon, le temps de l'autre n'arrive pas non plus. « Tout effacer » ferme l'import : son temps ne revient pas après l'effacement. Limite admise : un jeu de ce launcher effacé pendant l'attente revient avec son temps quand le launcher est enfin lu. La marque est posée même quand aucun launcher n'a de temps : un launcher absent à l'import, et installé plus tard, n'est pas importé.

**Hors liste minimale** : l'app Xbox et le Game Pass (choix par défaut de la PR #2, à confirmer par le mainteneur). Leurs jeux sont des paquets protégés dans `WindowsApps` ; ils restent détectables par les règles générales si l'exécutable est visible.

---

## R8. Classer un programme

**Décision** : une fonction pure du cœur, testée par tableau, qui prend ce qu'on sait d'un processus et rend « jeu », « non reconnu » ou « ignoré ». Ordre des règles :

1. Correction de l'utilisateur pour ce programme (c'est un jeu, pas un jeu) : elle l'emporte toujours (principe II).
2. Exécutable sous un dossier d'installation d'un launcher (R7) : jeu.
3. Exécutable présent dans le catalogue embarqué de jeux connus (construit à partir du panel de SC-001, issue #6) : jeu.
4. Émulateur connu (RetroArch, Dolphin, PCSX2, RPCS3, Ryujinx, Cemu, DuckStation, PPSSPP, etc.) : jeu, sous le nom de l'émulateur (FR-057).
5. Liste d'exclusion embarquée (navigateurs, outils de développement, bureautique, lecteurs vidéo, launchers eux-mêmes, OBS, Discord, écrans de verrouillage et économiseurs d'écran…), et tout programme du dossier de Windows (`C:\Windows\`, ou `drive_c/windows` d'un préfixe Wine : écran de verrouillage `LockApp.exe`, ouverture de session) : ignoré, rien n'est conservé (FR-004, FR-042).
6. Indices de jeu (fichiers d'un moteur à côté de l'exécutable : `UnityPlayer.dll` ou dossier `*_Data`, `Engine/Binaries` d'Unreal, paquet Godot ; `steam_api64.dll` ; exécutable Windows lancé par Wine ; plein écran au premier plan pendant au moins 2 minutes) : non reconnu (FR-008).
7. Sinon : ignoré.

La liste d'exclusion (règle 5) est vérifiée avant la règle 2, et pas seulement après la règle 4 : un non-jeu installé par un launcher (OBS ou Blender sur Steam, Battle.net dans le préfixe Wine d'un jeu Lutris) ou un outil qui porte l'identifiant Steam d'un jeu (Proton, Steam Linux Runtime) reste un non-jeu (FR-004). Seule exception, les machines virtuelles comme Java : exclues partout (IntelliJ), sauf sous le dossier d'un jeu installé ou avec son identifiant Steam (Slay the Spire). Quand plusieurs dossiers d'installation contiennent l'exécutable, le plus précis l'emporte (un jeu dans le préfixe Wine d'un autre). Le catalogue, les émulateurs et les exclusions ne partagent aucun exécutable, donc cela ne change rien aux règles 3 et 4. Le catalogue et les émulateurs donnent à chaque titre un identifiant stable (`game_source.external_id`), indépendant de son nom affiché.

Quand une version plus récente exclut, par son nom ou par le dossier de Windows, un programme déjà en base que l'utilisateur n'a pas tranché : un non reconnu est oublié avec ses sessions au démarrage de l'agent ; un programme rangé dans un jeu (un gestionnaire de plantage comme `UnityCrashHandler64.exe`, enregistré avant que les listes ne l'excluent) n'est plus suivi, mais garde ses sessions, qui sont du temps de ce jeu (data-model.md, `program`). Java n'est pas concerné : une machine virtuelle rangée dans un jeu le garde, même quand le dossier de ce jeu n'est plus lu (exception ci-dessus).

Les indices ne regardent que le système de fichiers autour de l'exécutable et la géométrie ou l'état plein écran de la fenêtre, jamais le processus lui-même (principe IV). Le temps d'un programme non reconnu est mesuré comme celui d'un jeu mais n'entre dans aucune stat tant que l'utilisateur n'a pas tranché.

**Alternative écartée** : un modèle statistique de classification (opaque, contraire au principe II « honnête », et inutile tant que les règles tiennent SC-001 et SC-002).

---

## R9. Veille, hibernation et heure

**Décision** :
- Veille (FR-053) : détection par saut d'horloge entre deux sondages (plus de trois intervalles sans tick), complétée par les signaux du système quand ils sont disponibles (`PowerRegisterSuspendResumeNotification` sous Windows, `NSWorkspace.willSleepNotification` sous macOS, signal `PrepareForSleep` de logind sous Linux). La session est close au dernier tick avant la veille ; si le jeu tourne encore au réveil, une nouvelle commence.
- Heure locale (FR-054) : le décalage que donne le système à cet instant, changements d'heure compris. Chaque session stocke son début en UTC et la date locale de son début, calculée au moment où elle commence. Une session à cheval sur minuit appartient en entier à cette date ; un changement de fuseau ne réattribue pas le passé.
- Premier jour de la semaine : `GetLocaleInfoEx(LOCALE_IFIRSTDAYOFWEEK)` sous Windows, `NSCalendar.currentCalendar.firstWeekday` sous macOS, `nl_langinfo(_NL_TIME_FIRST_WEEKDAY)` sous Linux (glibc), lundi par défaut. Sous Linux, l'agent lit la locale de `LC_TIME` par `newlocale` et `nl_langinfo_l`, sans changer celle du processus, et compte le rang à partir de `_NL_TIME_WEEK_1STDAY` (une date, dimanche ou lundi selon la locale) ; la locale `C` vaut lundi. Le signal `PrepareForSleep` de logind attend dans la connexion D-Bus jusqu'au sondage suivant, sans fil à part.

**Note agent (L12)** : le suivi, seul à tenir la base, tourne dans sa propre tâche ; le fil principal ne tient que l'icône (`pkg/agent/agent.blood`). Sous Windows et macOS, un menu ouvert retient en effet ce fil jusqu'à sa fermeture : le suivi y serait arrêté, et l'écart passerait pour une veille. Un sondage, la publication de l'état, puis l'attente des commandes de l'interface jusqu'au sondage suivant. Sous macOS, `NSWorkspace` ne livre ses notifications de veille et de réveil que si la boucle d'événements du fil principal tourne : l'agent l'y fait tourner sans cesse (R5), et le saut d'horloge de cette décision reste le filet.

**Fin de la session de l'ordinateur** : `WM_ENDSESSION` sous Windows et `applicationShouldTerminate:` sous macOS arrêtent l'agent comme « Quitter » : la session de jeu en cours est close et écrite avant que le système n'arrête le processus (`pkg/platform/system_asks.blood`). Windows n'envoie ce message qu'à une fenêtre de premier niveau : l'agent en a une, jamais montrée, sur un fil à elle. Le chemin de macOS n'a pas encore été essayé sur un Mac.

---

## R10. Zone de notification et démarrage automatique

**Icône** : le paquet [`menubar`](https://github.com/lucilu1320/blood-menubar) v0.7.0, sur les trois OS, tant que la bibliothèque standard de Blood n'a pas de zone de notification. L'agent la tient sur son fil principal (`pkg/agent/tray.blood`). Sous Linux, elle passe par StatusNotifierItem (D-Bus, sans GTK). Sans zone de notification (GNOME sans extension), l'agent tourne sans icône et l'app s'ouvre comme une autre (FR-014).

`menubar` dessine un symbole de sa liste, pas une image de l'app. L'icône est son symbole `timer`. Pendant une session :

- Windows : le symbole passe à l'orange ;
- Linux : le symbole, pris au thème du bureau, laisse place à un carré orange, seule façon qu'a `menubar` d'y montrer une couleur ;
- macOS : rien ne change, la barre des menus colore elle-même l'icône.

**Choix remplacé le 2026-12-31** : `tray-icon` avec la boucle de `tao`, et `ksni` sous Linux. L'icône était alors un cadran dessiné par l'app, dont l'aiguille devenait un point pendant une session ([design-system.md](../../docs/design/design-system.md), section 4).

**Démarrage automatique** (FR-001) et sa désactivation par l'utilisateur (FR-016) :

| OS | Inscription | Détection d'une désactivation |
| --- | --- | --- |
| Windows | valeur `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` | `HKCU\…\Explorer\StartupApproved\Run` marque l'entrée désactivée depuis le Gestionnaire des tâches |
| macOS | agent de lancement `SMAppService.agent(plistName:)`, `.plist` livré dans `Contents/Library/LaunchAgents/` du paquet | `status` vaut `requiresApproval` (désactivé dans Réglages Système → Ouverture) |
| Linux | fichier `~/.config/autostart/temps-de-jeu.desktop` ; portail `Background` sous Flatpak | fichier absent, `Hidden=true` ou `X-GNOME-Autostart-enabled=false` (de même pour MATE) |

**Note Linux (L11)** : l'inscription crée le fichier `.desktop` s'il n'existe pas, et le réécrit s'il est actif mais pointe ailleurs (app déplacée ou mise à jour) ; désactivé par la personne (`Hidden`, `X-*-Autostart-enabled`), il n'est jamais touché (FR-016). L'écriture passe par un fichier temporaire, renommé ou lié, pour ne jamais laisser un fichier à moitié écrit. Supprimé, il vaut « non inscrit », et l'app ne l'inscrit de nouveau qu'à un premier lancement. Dans une AppImage, le fichier lance l'AppImage elle-même, jamais son contenu monté le temps d'une exécution ; `TryExec` le rend muet si elle est supprimée (R15). Le portail `Background` de Flatpak ne sert que si l'app est un jour publiée sous ce format.

**Note macOS (L10)** : `SMAppService.mainApp` relancerait l'app entière, fenêtre comprise, à chaque ouverture de session ; FR-001 demande l'agent seul, en arrière-plan. L'app inscrit donc un agent de lancement dont le `.plist` lance l'exécutable du paquet avec `--agent` (`BundleProgram`, `ProgramArguments`). Ce fichier est à livrer avec le paquet de l'app (lot d'empaquetage). Le système refuse d'inscrire un agent déjà inscrit ou désactivé par la personne : l'adaptateur n'inscrit que s'il ne l'est pas, pour que l'inscription à chaque lancement ne touche jamais au choix de la personne (FR-016). Après une mise à jour qui change le `.plist` ou l'exécutable, Apple demande de réinscrire l'agent : à faire seulement s'il est actif (`Enabled`), jamais s'il a été désactivé (lot d'empaquetage).

L'inscription a lieu au premier lancement. Si l'utilisateur la désactive ensuite, l'app ne la réactive jamais d'elle-même (FR-016) : elle le signale dans sa fenêtre.

---

## R11. Réseau : jaquettes, noms officiels, mise à jour

**Décision** : client HTTP de Blood (paquet `http`) avec TLS d'AWS-LC (`tls.awslc`), appelé seulement par l'agent, seulement si le réglage « Accès à Internet » est actif (FR-036).

- **Noms officiels** : ceux des launchers, déjà lus localement (R7), suffisent dans la plupart des cas, sans réseau.
- **Jaquettes** : pour un jeu Steam, image publique du CDN de Steam par identifiant d'application ; pour GOG, API publique des produits par identifiant ; pour Lutris et Heroic, les images déjà en cache sur la machine. Aucune clé d'API, aucun compte. Les autres jeux gardent le visuel de remplacement du design system.
- Requêtes limitées à l'identifiant du jeu (FR-034) ; une fois récupérées, les métadonnées ne sont plus redemandées (FR-035, SC-008) ; un échec est retenté au plus une fois par jour.
- **Mise à jour** (FR-038) : `GET <relais>/v1/release/latest`, au plus une fois par jour, avec `If-None-Match` ; résultat affiché dans la fenêtre seulement. Une app installée télécharge ensuite la version (R15).
- **Relais** (FR-034, FR-038) : toutes ces requêtes passent par le relais du projet, `https://temps-de-jeu.thanaen.dev/` (code dans `proxy/`, contrat dans [contracts/proxy.md](contracts/proxy.md)). Steam et GOG ne voient que lui, jamais l'adresse IP de la machine, et GitHub ne la voit que pour les fichiers d'une mise à jour (R15) ; le relais ne garde rien et ne transmet que l'identifiant du jeu. Relais injoignable : l'app ne contacte pas les services en direct, elle redemande le lendemain.

**Choix remplacé le 2026-12-31** : `ureq` avec `rustls` et `ring`, remplacés avec le langage (R1). Deux différences : `HTTPS_PROXY` n'est plus suivi, le client HTTP de Blood ne le lit pas ; `TDJ_RELAY_URL`, qui changeait l'adresse du relais dans un build de débogage, n'existe plus. Les tests fournissent un relais local à la place (`tdj.net.Relay.Live`).

*Mise en œuvre (T050)* : `pkg/net/net.blood` porte la configuration HTTP : HTTPS seulement, une connexion par requête, certificats racines du système (un proxy d'entreprise qui inspecte TLS y a son autorité), 30 s au plus, aucune redirection suivie sauf pour les fichiers d'une mise à jour. La requête de mise à jour (adressée au relais) n'a pour en-têtes que `Accept`, `Accept-Encoding`, `Host`, `User-Agent: temps-de-jeu` (sans version) et `If-None-Match`. L'agent la lance sur un fil à part et range la réponse au sondage suivant ; l'heure de la tentative est notée avant la requête, en mémoire et en base, si bien qu'un échec, un redémarrage ou une base qui refuse d'écrire ne la répète pas le même jour. Le relais répond `{"tag":null}` tant qu'aucune version n'est publiée ; tout autre statut que 200 ou 304 est un échec, retenté le lendemain. La dernière étiquette vue reste en base et la fenêtre la signale dès l'ouverture, tant qu'elle est plus récente que l'app ; une étiquette de pré-version n'est jamais signalée. Le réglage est dans la table `setting` (`internet_access`, coupé à `0`, actif sans ligne, coupé s'il est illisible).

*Mise en œuvre (T055, Steam et GOG)* : ces appels sont aujourd'hui faits par le relais ; l'app demande `<relais>/v1/<steam|gog>/<id>` (`{"known":true,"name":…,"cover":true}` ou `{"known":false}`), puis `/cover` si `cover` est vrai. Steam par `IStoreBrowseService/GetItems` (identifiant de l'application et pays fixe `US`, sans quoi rien ne revient ; aucune clé), qui donne le nom et le format d'adresse des images ; la jaquette est `library_capsule` (300 × 450), servie par `shared.steamstatic.com/store_item_assets/`. GOG par `api.gog.com/v2/games/<id>` : titre dans `_embedded.product.title`, jaquette verticale de Galaxy dans `_links.boxArtImage`. Un identifiant qui n'est pas une suite de chiffres ne part jamais. L'agent demande un jeu à la fois, sur un fil à part, le plus ancien d'abord ; hors d'une partie, une réponse réveille sa boucle et le jeu suivant part une seconde au moins après le précédent (120 requêtes par minute au plus, pour 300 admises par le relais), sans attendre un sondage ; pendant une partie ou après un échec du relais, il attend le sondage suivant ; la tentative est notée en base (`failed`) avant la requête, si bien qu'un agent arrêté en route ne la refait pas avant un jour. Réponse : `fetched` (nom et jaquette, l'un ou l'autre pouvant manquer) ou `unavailable` (la boutique ne connaît pas le jeu), jamais redemandés ; `failed` retenté le lendemain. Chez Steam, un jeu inconnu revient avec `success` différent de 1 ; une liste vide est traitée comme un échec, retenté le lendemain. Le relais ne suit l'adresse d'une jaquette que vers les hôtes d'images des deux boutiques, en HTTPS. Une réponse qui n'est pas une image (JPEG, PNG ou WebP, reconnus à leurs premiers octets) ne fait pas de jaquette. Les fichiers vont dans `covers/<id du jeu>-<heure d'arrivée en ms>.<ext>` du dossier de données (l'heure rend le nom unique : le cache d'images de l'interface est indexé par chemin, et SQLite peut reprendre l'identifiant d'un jeu supprimé), écrits d'un coup (`.part` puis renommage) ; au démarrage de l'agent et quand il n'a plus rien à demander, il retire ceux que la base ne cite plus (jeux supprimés). Tout à jour, la base n'est relue que toutes les 10 minutes, ou au sondage qui y a écrit (un jeu vient d'être reconnu) ; accès coupé, rien n'est demandé, et l'accès rouvert sert dès le sondage suivant. 

*Mise en œuvre (T055, Lutris et Heroic)* : la même file sert les jeux Lutris et Heroic, après Steam puis GOG pour un jeu connu de plusieurs, et seulement accès ouvert, comme le dit la phrase des Réglages, alors que rien ne part sur le réseau. Lutris garde la jaquette qu'il a téléchargée dans le dossier `coverart` à côté de `pga.db` (`DATA_DIR/coverart`, `<slug>.jpg` ou `.png`, lutris/settings.py) ; un identifiant qui sortirait de ce dossier n'est pas suivi. Heroic garde les images de sa grille dans `images-cache`, sous l'empreinte SHA-256 de leur adresse en hexadécimal, sans extension (src/backend/images_cache.ts) ; l'adresse est `art_square` dans `store_cache/legendary_library.json` (clé `library`), `store_cache/gog_library.json` ou `sideload_apps/library.json` (clé `games`), suivie de `?h=400&resize=1&w=300` pour un jeu Epic (getImageFormatting). Une jaquette absente du cache (pas encore affichée par le launcher), illisible ou dans un autre format que JPEG, PNG ou WebP est un échec, retenté le lendemain ; le nom reste celui du launcher. Une adresse `file://` d'un jeu ajouté à la main n'est pas suivie.

*Mise en œuvre (T057, réglage)* : la bascule « Accès à Internet » de l'écran Réglages envoie `set_setting` à l'agent, sur une connexion à part ; l'agent écrit le réglage, le relit et publie (`data_changed`) sans attendre le sondage. Une demande de jaquette en route relit l'accès avant chacune de ses requêtes : coupé entre-temps, rien ne part, et le jeu est retenté le lendemain. Accès coupé, une mise à jour déjà trouvée n'est plus signalée. La bascule reprend ce que dit la base une fois toutes ses demandes répondues, et à chaque `data_changed`.

**Alternatives écartées** : IGDB (identifiants d'application Twitch à embarquer dans un logiciel libre) ; SteamGridDB (clé par utilisateur, contraire au principe I).

---

## R12. Communication entre l'agent et l'interface

**Décision** : socket local (`pkg/platform/ipc.blood` : tube nommé sous Windows, socket Unix ailleurs), messages JSON délimités par des sauts de ligne, version de protocole échangée à la connexion. Le socket sert aussi de verrou d'instance unique : un second agent qui ne peut pas s'y lier s'arrête. Détail dans [contracts/ipc.md](contracts/ipc.md).

**Raisons** : un seul processus ouvre la base (R3), donc les lectures et les corrections passent par l'agent ; l'interface reçoit l'état en direct (jeu en cours, durée) sans relire la base chaque seconde.

**Note agent (L12)** : chaque connexion a un fil qui lit et un fil qui écrit ; la boucle de suivi ne touche jamais un socket. Elle publie son état dans un concentrateur qui met le message dans la file de chaque interface connectée (files non bornées : le suivi n'attend jamais, et une interface figée rattrape son retard quand elle relit, un `live` toutes les 10 secondes pesant quelques Ko par heure ; une connexion n'est retirée que quand l'écriture échoue, l'autre bout ayant disparu, ou que sa lecture finit). `live` part à la connexion, quand l'état change (ni l'heure, ni les minutes jouées, ni le total du jour pendant une session : l'interface les interpole) et toutes les 10 secondes pendant une session ; `data_changed` part après tout sondage qui a écrit. Les commandes passent du fil de lecture à la boucle, qui répond sur la connexion d'origine. Les lectures suivent le même chemin et se font entre deux sondages, sur le fil du suivi.

**Choix remplacé le 2026-12-31** : la crate `interprocess`, et le protocole 1, sans lectures. Les noms du tube et du socket n'ont pas changé.

---

## R13. Langue, textes et accessibilité

- Traductions : une fonction par texte dans `pkg/ui/logic/text_*.blood`, qui écrit les deux langues dans un `match` sur `tdj.Lang`. Un texte oublié dans une langue ne compile pas. En français, 0 et 1 prennent le singulier, comme le veut le design system. **Choix remplacé le 2026-12-31** : `fluent-bundle` et ses catalogues `locales/{fr,en}/*.ftl`, qu'un test devait comparer.
- Langue de l'OS : lue par le service `Regional` de `tdj.platform`, qui donnent aussi le premier jour de la semaine et le réglage « réduire les animations » depuis une seule source par OS (langue d'affichage sous Windows, préférences sous macOS, ordre de préférence gettext sous Linux) ; une bibliothèque générique de locale n'aurait pas lu ces réglages. Français si la langue commence par `fr`, anglais sinon (FR-015).
- Format des heures d'horloge (« 20:12 » ou « 8:12 PM ») lu par les mêmes adaptateurs : `LOCALE_SSHORTTIME` sous Windows ; sous macOS, le modèle de `dateFormatFromTemplate` pour « j », qui suit le réglage « Heure sur 24 heures » ; sous Linux, sur un bureau GNOME ou Pantheon, la clé `org.gnome.desktop.interface clock-format` par le portail des réglages (ailleurs, le portail peut rendre la valeur par défaut du schéma, que personne n'a choisie), sinon `T_FMT` de la locale `LC_TIME` (KDE règle les formats par la locale elle-même). 24 heures à défaut.
- Durées et nombres formatés par le cœur selon `DESIGN.md` (« 2 h 05 », « 41 min », espaces insécables, U+00A0 pour les milliers).
- Réduction des animations : `SPI_GETCLIENTAREAANIMATION` sous Windows, `accessibilityDisplayShouldReduceMotion` sous macOS, sous Linux, sur un bureau GNOME ou Pantheon, la clé `org.gnome.desktop.interface enable-animations` lue par le portail des réglages (XDG Desktop Portal), avec repli sur `AnimationDurationFactor` de `kdeglobals` (KDE).

---

## R14. Tests

- **Cœur** : horloge et sources injectables ; scénarios rejoués comme une suite d'observations datées (processus présents, premier plan, dernière action, veille). Chaque cas limite de la spec a son scénario (FR-050 à FR-057).
- **Catalogues** : fichiers réels anonymisés dans `tests/fixtures/`.
- **Stockage** : base temporaire par test ; tests de migration depuis chaque version du schéma (`pkg/store/testdata/`).
- **Interface** : une fenêtre sans écran (`pkg/ui/app_bench_tests.blood`), pilotée au clavier et à la souris, pour les états (vide, premier lancement, pire cas du design system) ; captures relues hors CI.
- **Performance** : bancs `scripts/bench-*.sh` et garde-fous par comptage (écritures en base par heure de jeu simulée, réveils par minute), conformément à `docs/perf/README.md`.
- **Panel** : SC-001 et SC-002 mesurés à partir des listes de l'issue #6, avant chaque version.

---

## R15. Installation et mises à jour

**Décision** : [Velopack](https://velopack.io), comme Bientôt : outil `vpk` à une version épinglée, installeur sans droits administrateur sous Windows, AppImage sous Linux (x86_64 et ARM64), versions publiées sur GitHub par `.github/workflows/release.yml`. Le détail (noms, canaux, étapes) est dans [contracts/packaging.md](contracts/packaging.md).

**Pourquoi** : un seul outil installe, met à jour et désinstalle, sans élévation ; le mainteneur l'exploite déjà pour Bientôt.

**Le contrat de Velopack, parlé directement.** Velopack n'a pas de bibliothèque pour Blood. `pkg/update` lit donc `releases.<canal>.json`, télécharge le paquet complet, vérifie sa taille et son empreinte SHA-256, puis lance `Update.exe` (ou `UpdateNix` dans une AppImage), qui installe. Il répond aussi aux étapes de l'installeur (`--veloapp-install`, `-updated`, `-obsolete`, `-uninstall`). Les paquets différentiels sont publiés mais l'app ne s'en sert pas : chaque mise à jour télécharge le paquet entier.

**Choix remplacé le 2026-12-31** : la crate `velopack`, tenue à la même version que `vpk` par `Cargo.lock`. Elle téléchargeait les différentiels.

- **L'agent s'en charge.** Il tourne en permanence, fait seul des requêtes (R11) et sait si une session est ouverte. La vérification quotidienne ne change pas ; quand elle trouve une version plus récente, l'agent lit la liste des paquets et les télécharge sur un fil à part, sans jamais commencer pendant une session de jeu (principe IV). Un échec est retenté le lendemain, ou au prochain démarrage de l'agent.
- **Quand installer.** L'installation arrête l'agent. Elle attend donc qu'aucun jeu ne tourne et qu'aucune fenêtre ne soit connectée depuis une minute, puis relance l'agent seul. Dans la fenêtre, « Installer la version X » la déclenche tout de suite, sauf pendant une session, et la fenêtre se rouvre. L'agent n'essaie qu'une fois de lui-même chaque version (`update_install_tried`) : un échec relance l'ancienne version, qui recommencerait sans fin. Le bouton reste.
- **Au démarrage de l'app**, l'exécutable répond d'abord aux étapes de l'installeur, puis s'arrête. Il n'installe jamais à ce moment-là : l'installation se ferait à l'ouverture de session ou de la fenêtre, même jeu en cours.
- **Source des paquets.** L'app lit la liste et les paquets par le relais (`/updates/`), qui renvoie vers GitHub. Aucune requête ne porte l'identifiant d'installation que la bibliothèque de Velopack envoie (FR-038). Couper « Accès à Internet » arrête un téléchargement en route ; il reprend quand l'accès revient.
- **Dossier des paquets sous Linux** : `updates/`, dans le dossier de données. Velopack les met d'office dans `/var/tmp/velopack`, ouvert à tous les comptes de la machine : un autre compte pourrait y déposer un paquet que l'app installerait.
- **Hors d'une copie installée** (exécutable construit depuis les sources), rien de tout cela n'existe : la nouvelle version est signalée, sans plus. Le build perso a sa propre mise à jour ([docs/perso.md](../../docs/perso.md)).
- **Désinstallation Windows** : l'app retire sa valeur `Run`, si elle désigne bien cet exécutable. L'historique reste dans le dossier de données (principe VII) ; « Tout effacer » sert à le supprimer avant. Si le démarrage automatique était actif, sa marque (`autostart_registered_at`) est vidée, pour qu'une réinstallation l'inscrive de nouveau ; désactivé par la personne, il le reste (FR-016).
- **Linux** : une AppImage n'a pas d'installeur. À son premier lancement, elle ajoute son entrée au menu des applications ; déplacée, elle la corrige ; retirée du menu, elle n'y revient pas.

**Écart macOS** (principe V) : Velopack sait faire un paquet macOS, mais Gatekeeper le bloque sans signature Developer ID ni notarisation, donc sans compte développeur Apple. Il faudrait aussi y livrer le `.plist` de R10. La nouvelle version y est signalée, sans installation.

**Sans signature sous Windows** : SmartScreen avertit au premier lancement de l'installeur. L'attestation de provenance de GitHub permet de vérifier d'où vient un fichier, mais Windows n'en tient pas compte.

**Alternatives écartées** : MSI ou Inno Setup (installation seule, mise à jour à écrire) ; Microsoft Store et Flatpak (publication et mises à jour hors de notre main, bac à sable qui gêne la lecture des processus) ; étendre au public la mise à jour du build perso (un exécutable seul, sans installeur ni différentiel, et un jeton d'accès).

**À vérifier sur matériel** : installation, mise à jour et désinstallation d'une AppImage sur un vrai bureau Linux.
