---
description: "Tâches de la v1 : suivi automatique du temps de jeu"
---

# Tâches : Suivi automatique du temps de jeu

**Entrée** : `specs/001-suivi-temps-de-jeu/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests** : demandés. La constitution exige que la détection et le calcul du temps soient couverts par des tests automatisés avant fusion, et que chaque source de détection soit vérifiée sur des cas réels. Dans chaque phase, les tests s'écrivent d'abord et doivent échouer avant l'implémentation.

**Organisation** : une phase par user story, dans l'ordre de priorité de la spec. Les tâches sont regroupées en **lots** (L01, L02…) : un lot = une issue = une PR. La table « Lots et issues » en fin de fichier fait le lien.

**Note du 2026-12-31** : ces tâches ont construit la version Rust de l'app, réécrite depuis en Blood. Elles restent telles quelles, comme historique : leurs chemins `crates/…` et leurs commandes `cargo` n'existent plus. L'arborescence actuelle est dans [plan.md](plan.md).

## Format : `[ID] [P?] [Story] Description`

- **[P]** : parallélisable (fichiers différents, aucune dépendance sur une tâche non finie).
- **[USn]** : user story de la spec servie par la tâche.
- Chemins selon la structure de [plan.md](plan.md) : `crates/<crate>/src/…`, `tests/fixtures/…`, `benches/…`.

## Contraintes valables pour chaque lot

Elles ne font pas l'objet d'un lot à part ; chaque PR les respecte et la relecture le vérifie :
- aucun compte, aucune donnée d'usage ni d'historique envoyée (FR-030) ; seul `crates/net` ouvre des connexions, et la détection n'en dépend jamais (FR-037) ;
- aucune limite, alerte ni action sur les jeux ou l'utilisateur, chiffres sans jugement (FR-040) ;
- aucun droit administrateur, aucune injection, lecture mémoire, surcouche ni pilote (FR-041) ;
- aucune notification système (FR-043).

---

## Phase 1 : Mise en place

**But** : un workspace qui compile et se teste sur les trois OS.

### L01 · Squelette du workspace et fenêtre GPUI (issue #5)

- [x] T001 Créer le workspace Cargo (`Cargo.toml`, édition 2024, dépendances épinglées dans `[workspace.dependencies]`) et `rust-toolchain.toml` à la version minimale qu'exige `gpui-pre` (research.md R1)
- [x] T002 [P] Créer `crates/core` (lib sans dépendance d'interface ni d'OS) avec un premier test
- [x] T003 [P] Créer `crates/ui` avec `gpui-pre` et `gpui-component` épinglés, et `crates/ui/src/theme.rs` adapté de `docs/design/theme.rs` (couleurs, tailles, rayons de `docs/design/tokens.json`)
- [x] T004 [P] Embarquer Instrument Sans et Azeret Mono (licence OFL jointe) dans `crates/ui/assets/fonts/` ; vérifier les chiffres tabulaires d'Instrument Sans via `FontFeatures`, sinon basculer les chiffres en Azeret Mono comme prévu par le design system
- [x] T005 Créer `crates/app` (binaire `temps-de-jeu`) qui ouvre une fenêtre vide au fond `bg_app`, 820 × 660 au minimum ; argument `--agent` reconnu mais encore sans effet
- [x] T006 Retirer le garde-fou « pas de Cargo.toml » de `.github/workflows/ci.yml`, ajuster les paquets Linux nécessaires à GPUI ; CI verte sur les trois OS

---

## Phase 2 : Fondations (bloquant)

**But** : stockage, frontières OS et communication entre processus. Aucune story ne commence avant la fin de cette phase.

### L02 · Stockage SQLite et migrations (issue #12)

- [x] T007 Créer `crates/store` : ouverture de la base dans le dossier de données (`dirs`, variable `TDJ_DATA_DIR`), WAL, `synchronous=FULL` (#77), connexion en lecture seule pour l'interface (research.md R3)
- [x] T008 Écrire la migration initiale dans `crates/store/src/migrations/0001_initial.sql` : tables `game`, `game_source`, `program`, `session`, `prior_time`, `game_metadata`, `setting`, `app_state` avec les colonnes et contraintes de data-model.md (`program.state`, `program.game_id`, `session.active_ms`, `session.launched_ms`, `session.local_date`, `session.purge_after`, `game.merged_into`, unicité `game_source(launcher, external_id)`, `program.identity`)
- [x] T009 [P] Test : base créée de zéro, puis rouverte sans perte ; contraintes de data-model.md refusées en base (`program.game_id` obligatoire si `program.state = game`, `session.active_ms <= session.launched_ms`) dans `crates/store/tests/schema.rs`
- [x] T010 Requêtes d'écriture de l'agent dans `crates/store/src/write.rs` : créer ou retrouver un programme par `program.identity`, ouvrir une session, point de contrôle, clore, clore au démarrage les sessions `session.is_open = 1` (FR-007)
- [x] T011 Purge des lignes dont `purge_after` est passé, à l'appel et au démarrage, dans `crates/store/src/purge.rs`, avec test

### L03 · Frontières OS, sources factices et protocole (issue #13)

- [x] T012 Définir les traits de contracts/platform.md dans `crates/core/src/platform.rs` (`ProcessSource`, `ForegroundSource`, `ActivitySource`, `PowerEvents`, `Autostart`, `Regional`) et `crates/core/src/clock.rs` (horloge injectable)
- [x] T013 [P] Sources factices pilotées par un scénario daté dans `crates/core/src/testing.rs` (derrière une fonction `testing`) : processus qui apparaissent et disparaissent, premier plan, dernière action, veille
- [x] T014 [P] Messages de contracts/ipc.md dans `crates/core/src/protocol.rs` (`serde`), avec test d'aller-retour JSON de chaque message
- [x] T015 Transport IPC dans `crates/agent/src/ipc.rs` et `crates/ui/src/agent_client.rs` (`interprocess`) : socket local, `hello` avec version de protocole, verrou d'instance unique ; test d'intégration : un second agent s'arrête
- [x] T016 Lancement de l'agent par l'interface quand le socket ne répond pas, dans `crates/app/src/main.rs` (research.md R2)

---

## Phase 3 : User Story 1, le suivi se fait tout seul (P1) 🎯 MVP

**But** : chaque session de jeu est enregistrée sous le bon nom sans rien régler.

**Test indépendant** : sur une machine vierge, ouvrir l'app une fois, jouer à trois jeux de sources différentes ; les trois sessions existent sous le bon nom, temps lancé juste à la minute (quickstart.md).

### L04 · Moteur de suivi et mesure du temps (issue #14)

- [x] T017 [P] [US1] Tests de scénarios dans `crates/core/tests/tracker.rs`, un par règle : ouverture et clôture sous 30 s (FR-005), session de moins d'une minute gardée (FR-006), inactivité de plus de 5 min arrêtée à la dernière action (FR-050), action manette (FR-051), deux jeux dont un seul au premier plan (FR-052), veille et réveil (FR-053), session à cheval sur minuit et changement d'heure (FR-054), premier plan inconnu (FR-056)
- [x] T018 [US1] Machine à états des sessions dans `crates/core/src/tracker.rs` : calcul de `session.active_ms` et `session.launched_ms`, `session.local_date` et `session.utc_offset_min` au début (`jiff`), `session.precision`, détection de veille par saut d'horloge (research.md R9)
- [x] T019 [US1] Intervalle de sondage adaptatif (5 s pendant un jeu, 10 s sinon) et point de contrôle toutes les 60 s dans `crates/core/src/tracker.rs` (FR-007)

### L05 · Classement des programmes (issue #15)

- [x] T020 [P] [US1] Tests de classement par tableau dans `crates/core/tests/classify.rs` : chaque règle de research.md R8, dans l'ordre, et le corpus de faux positifs de l'issue #6 (SC-002)
- [x] T021 [US1] Fonction pure de classement dans `crates/core/src/classify.rs` : correction de l'utilisateur (`program.decided_by_user`), launcher, catalogue embarqué, émulateur (FR-057), exclusion (FR-004), indices de moteur et de plein écran, sinon ignoré ; rien n'est gardé pour un programme ignoré (FR-042)
- [x] T022 [P] [US1] Listes embarquées dans `crates/core/data/` : exclusions, émulateurs, catalogue de jeux connus tiré du panel de l'issue #6
- [x] T023 [US1] Regroupement d'un même titre vu par plusieurs sources (`game_source.external_id`, sinon nom normalisé) dans `crates/core/src/identity.rs` (FR-003)

### L06 · Catalogue Steam (trois OS, Proton) (issue #16)

- [x] T024 [P] [US1] Fichiers réels anonymisés dans `tests/fixtures/steam/` : `libraryfolders.vdf`, plusieurs `appmanifest_*.acf`, une ligne de commande `reaper SteamLaunch AppId=…` (reconstitués d'après le format public avec des comptes fictifs ; copies réelles anonymisées en L28)
- [x] T025 [US1] Trait `LauncherCatalog` de contracts/platform.md et module Steam dans `crates/launchers/src/steam.rs` : bibliothèques, jeux installés, identifiant par `SteamAppId` ou processus parent sous Linux (FR-002, FR-057) ; un launcher absent ou illisible est ignoré sans erreur

### L07 · Catalogues Windows : Epic, GOG, Battle.net, EA, Ubisoft (issue #17)

- [x] T026 [P] [US1] Fichiers et extraits de registre anonymisés dans `tests/fixtures/{epic,gog,battlenet,ea,ubisoft}/`, et petite abstraction du registre pour les tests dans `crates/launchers/src/registry.rs` (reconstitués d'après le format public avec des jeux fictifs ; copies réelles anonymisées en L28)
- [x] T027 [US1] Modules `crates/launchers/src/{epic,gog,battlenet,ea,ubisoft}.rs` (research.md R7) ; confirmer sur machine réelle les emplacements EA et Battle.net et corriger research.md s'ils diffèrent (la confirmation sur machine réelle passe en L28, avec les copies réelles des fichiers)

### L08 · Catalogues Linux et macOS : Lutris, Heroic, App Store (issue #18)

- [x] T028 [P] [US1] Fichiers anonymisés dans `tests/fixtures/{lutris,heroic,mac_app_store}/` (une `pga.db` minimale, écrite en SQL dans `pga.sql` et créée par les tests, les JSON de Heroic, un `Info.plist`)
- [x] T029 [US1] Modules `crates/launchers/src/{lutris,heroic,mac_app_store}.rs` (research.md R7)

### L09 · Adaptateurs Windows (issue #19)

- [x] T030 [US1] `crates/platform/src/windows/` : processus du compte par Toolhelp et `PROCESS_QUERY_LIMITED_INFORMATION` (FR-055, FR-041), premier plan par `GetForegroundWindow` à chaque tick (sans titre, FR-042), plein écran par géométrie, `GetLastInputInfo`, manettes par XInput directement, `PowerRegisterSuspendResumeNotification`, démarrage automatique `Run` et détection `StartupApproved` (FR-001, FR-016), langue d'affichage et premier jour de la semaine ; choix expliqués dans les notes Windows de research.md R4, R5 et R6
- [ ] T031 [US1] Vérifier sur machine réelle : manette vue en arrière-plan, stick qui dérive, désactivation depuis le Gestionnaire des tâches détectée, jeu lancé en administrateur depuis un launcher compté ; consigner le résultat dans research.md

### L10 · Adaptateurs macOS (issue #20)

- [x] T032 [US1] `crates/platform/src/macos/` : processus (`sysinfo`), `NSWorkspace.frontmostApplication`, `CGEventSourceSecondsSinceLastEventType`, manettes `gilrs`, notifications de veille de `NSWorkspace`, démarrage par un agent de lancement `SMAppService.agent(plistName:)` et son état, langue préférée, `firstWeekday` ; notes macOS de research.md R5, R6 et R10 (boucle du fil principal à faire tourner par l'agent, `.plist` à livrer avec le paquet)
- [ ] T033 [US1] Vérifier sur machine réelle qu'aucune autorisation n'est demandée pour la manette ; sinon, que le refus laisse le clavier et la souris comptés (`gilrs` ne le signale pas) ; vérifier l'inscription de l'agent de lancement et sa désactivation dans Réglages Système ; vérifier aussi le premier plan et la veille une fois l'agent câblé (L12) ; consigner dans research.md

### L11 · Adaptateurs Linux (X11 et Wayland) (issue #21)

- [x] T034 [US1] `crates/platform/src/linux/` : processus via `sysinfo`, Wine et Proton par la ligne de commande du chargeur, `SteamAppId` par celle de `reaper` (FR-057) ; X11 : `_NET_ACTIVE_WINDOW`, `_NET_WM_PID`, `_NET_WM_STATE_FULLSCREEN`, XScreenSaver (`x11rb`) ; Wayland : premier plan `Unknown`, inactivité par `ext-idle-notify-v1` version 2, Mutter ou `org.freedesktop.ScreenSaver` (`wayland-client`, `zbus`) ; manettes `gilrs` (evdev) ; `PrepareForSleep` de logind ; fichier XDG autostart et sa désactivation ; `nl_langinfo_l` pour le premier jour ; notes Linux de research.md R4, R5, R6, R9 et R10
- [x] T035 [US1] Vérifier sur une session Wayland la fiabilité de `_NET_ACTIVE_WINDOW` pour les jeux XWayland (research.md R5) ; s'il est fiable, l'utiliser pour eux et ne dégrader que les jeux Wayland natifs
- [ ] T035a [US1] Vérifier sur matériel : premier plan XWayland sous KWin (vérifié seulement sous Mutter, R5) ; inactivité sous GNOME et KDE avec un jeu SDL ouvert ; sous X11, effet de `XResetScreenSaver` des jeux SDL (research.md R6, limite sous X11) et repli à décider ; jeu Proton reconnu par son exécutable Windows et son identifiant Steam ; manette vue en arrière-plan ; désactivation du démarrage depuis les réglages du bureau

### L12 · Agent en arrière-plan (issue #22)

- [x] T036 [US1] Boucle de l'agent dans `crates/agent/src/run.rs` : sondage, classement, moteur de suivi, écriture via `crates/store`, purge au démarrage, inscription au démarrage automatique au premier lancement (FR-001)
- [x] T037 [US1] Diffusion de l'état en direct (`live`, `data_changed`) à l'interface connectée dans `crates/agent/src/ipc.rs`
- [x] T038 [US1] Test d'intégration de bout en bout dans `crates/agent/tests/end_to_end.rs` avec les sources factices : trois jeux, un programme non reconnu, un navigateur en plein écran, un arrêt brutal relancé, le tout sans aucun accès réseau (FR-004, FR-007, FR-008, FR-037)

---

## Phase 4 : User Story 2, voir en un coup d'œil combien j'ai joué (P1) 🎯 MVP

**But** : l'accueil dit combien on a joué aujourd'hui et cette semaine, à quoi, et ce qui est en cours.

**Test indépendant** : avec un historique connu, les totaux du jour et de la semaine et le classement sont exacts, lisibles en moins de 3 s (SC-005).

### L13 · Socle de l'interface : navigation, langues, formats (issue #23)

- [x] T039 [P] [US2] Tests de formatage dans `crates/core/tests/format.rs` : découpage des durées (« 2 h 05 » = 2 h et 5 min, 41 min, moins d'une minute distinct de zéro) et nombres avec U+00A0 pour les milliers (DESIGN.md) ; la durée écrite (« 2 h 05 », « moins de 1 min »), les accords 0 et 1 au singulier et les mots sont testés avec les catalogues, dans `crates/ui/src/i18n/tests.rs`
- [x] T040 [US2] Découpage des durées et formatage des nombres dans `crates/core/src/format.rs` (les mots et la durée écrite vivent dans les catalogues de l'interface)
- [x] T041 [US2] Traductions Fluent dans `crates/ui/locales/{fr,en}/main.ftl` et choix de la langue de l'OS par les adaptateurs `Regional` de `tdj-platform` (FR-015)
- [x] T042 [US2] Barre d'onglets Accueil / Historique / Jeux et icône Réglages dans `crates/ui/src/shell.rs`, barre de défilement et réglage « réduire les animations » de l'OS (research.md R13)

### L14 · Écran d'accueil (issue #24)

- [x] T043 [P] [US2] Requêtes d'agrégats du jour et de la semaine dans `crates/store/src/stats.rs` (temps de `session.active_ms` par `session.local_date`, jeu résolu par `game.merged_into`, premier jour de la semaine de l'OS), avec tests sur un historique connu
- [x] T044 [US2] Écran d'accueil dans `crates/ui/src/screens/home.rs` : temps du jour, de la semaine, 5 jeux puis « et N autres jeux », bandeau « En cours » mis à jour à la seconde à partir de l'état en direct (FR-010)
- [x] T045 [US2] États vide et premier lancement (bloc « Tout est prêt », ligne-lien vers un programme non reconnu) dans `crates/ui/src/screens/home.rs`
- [x] T046 [US2] Signaux discrets dans la fenêtre : programmes non reconnus en attente (FR-009), démarrage automatique désactivé (FR-016), « Mesure moins fine sur ce système » (FR-056), nouvelle version (FR-038), dans `crates/ui/src/banners.rs`
- [ ] T047 [US2] Relecture des trois relecteurs (Designer, UX Writer, captures) et mise à jour des maquettes si l'écran s'écarte du design

### L15 · Zone de notification et popover (issue #25)

- [x] T048 [US2] Icône dans l'agent : `tray-icon` avec la boucle `tao` sous Windows et macOS, `ksni` sous Linux, rien sans zone de notification, dans `crates/agent/src/tray.rs` (FR-014)
- [x] T049 [US2] Popover dessiné par l'app (`temps-de-jeu --popover`) dans `crates/ui/src/screens/popover.rs` : jeu en cours et sa durée, temps du jour, Ouvrir, « Quitter et arrêter le suivi » ; mesurer le délai d'apparition à froid, menu natif de repli au-delà de 300 ms (research.md R2)

### L16 · Vérification de mise à jour (issue #26)

- [x] T050 [US2] Dans `crates/net/src/update.rs` : requête GitHub Releases au plus une fois par jour, `If-None-Match`, aucun identifiant envoyé, sauf si « Accès à Internet » est coupé (FR-036, FR-038), lu directement dans la table `setting` (actif quand la ligne manque) puisque l'interrupteur arrive avec L19 ; test avec un serveur local

---

## Phase 5 : User Story 3, la bibliothèque et la fiche d'un jeu (P2)

**Test indépendant** : pour un jeu à l'historique connu, chaque chiffre de la fiche et sa place dans chaque tri sont exacts.

### L17 · Onglet Jeux : liste, tri, recherche (issue #58)

- [x] T051 [P] [US3] Requêtes de la bibliothèque dans `crates/store/src/library.rs` (tri par temps et par dernière session), avec tests
- [x] T052 [US3] Onglet Jeux dans `crates/ui/src/screens/games.rs` : liste virtualisée, tris, champ de recherche (`gpui-component`), état vide (FR-013)

### L18 · Fiche d'un jeu (issue #59)

- [x] T053 [P] [US3] Requêtes de la fiche dans `crates/store/src/game_detail.rs` : temps, sessions, moyenne, première et dernière date, série par jour ou par semaine, `prior_time.total_ms` à part (FR-011)
- [x] T054 [US3] Fiche dans `crates/ui/src/screens/game.rs` avec la visualisation du design system et la liste des sessions

### L19 · Jaquettes, noms officiels et réglage « Accès à Internet » (issue #60)

- [x] T055 [US3] Récupération dans `crates/net/src/metadata.rs` : CDN Steam, API produits GOG, caches locaux de Lutris et Heroic ; `game_metadata.status` et `game_metadata.last_attempt_at` (un échec retenté au plus une fois par jour) ; jamais redemandé une fois obtenu (FR-034, FR-035, SC-008)
- [x] T056 [US3] Visuel de remplacement et nom détecté hors ligne dans `crates/ui/src/cover.rs` (US 3, scénario 5)
- [x] T057 [US3] Écran Réglages dans `crates/ui/src/screens/settings.rs` avec l'interrupteur « Accès à Internet » et la phrase de FR-034 ; test qui coupe le réseau et vérifie qu'aucune requête ne part (FR-036)
- [x] T057a [US3] Réglages : un changement que l'agent refuse ou laisse sans réponse est signalé par un message (avec le message d'annulation, T064) ; aujourd'hui la bascule revient sans un mot à ce que dit la base

---

## Phase 6 : User Story 4, l'historique et les tendances (P2)

**Test indépendant** : avec trois mois d'historique, le calendrier et les comparaisons sont exacts.

### L20 · Calendrier et journée (issue #61)

- [x] T058 [P] [US4] Requêtes du calendrier par `session.local_date` dans `crates/store/src/history.rs`, session à cheval sur minuit comptée le jour où elle commence (FR-054), avec tests
- [x] T059 [US4] Onglet Historique dans `crates/ui/src/screens/history.rs` : calendrier d'intensité, jeux et sessions du jour sélectionné

### L21 · Comparaison de périodes (issue #62)

- [x] T060 [P] [US4] Tests de coupure dans `crates/core/tests/periods.rs` : semaine, mois, année ; période en cours coupée au même jour et à la même heure, session à cheval sur la coupure (FR-012 ; la somme jusqu'à la coupure, session à cheval comprise, est testée avec la base dans `crates/store/src/history/tests.rs`)
- [x] T061 [US4] Calcul dans `crates/core/src/stats.rs` et affichage de l'écart en mots, sans signe ni couleur (DESIGN.md)

---

## Phase 7 : User Story 5, corriger l'app quand elle se trompe (P2)

**Test indépendant** : écarter un programme compté à tort, renommer un jeu, vérifier partout ; chaque correction en 2 interactions au plus (SC-007).

### L22 · Programmes non reconnus et programmes écartés (issue #63)

- [x] T062 [P] [US5] Tests des transitions de `program.state` (data-model.md) et du délai d'annulation de 8 s dans `crates/store/tests/corrections.rs`
- [x] T063 [US5] Commandes `mark_not_game`, `mark_game`, `restore_dismissed`, `undo` dans l'agent (`crates/agent/src/run/corrections.rs`, écritures dans `crates/store/src/corrections.rs`), avec `program.purge_after` et `session.purge_after` (FR-020, FR-021, FR-024)
- [x] T064 [US5] Liste des programmes non reconnus et des programmes écartés, message d'annulation, dans `crates/ui/src/screens/programs.rs`

### L23 · Renommer, fusionner, séparer, supprimer (issue #64)

- [x] T065 [P] [US5] Tests : `game.custom_name` repris partout, fusion par `game.merged_into` et séparation qui rend chaque session à son `session.origin_game_id`, suppression de session et de jeu annulables (FR-022, FR-023, FR-025, FR-026)
- [x] T066 [US5] Commandes `rename_game`, `merge_games`, `split_game`, `delete_session`, `delete_game` dans `crates/agent/src/commands.rs`
- [x] T067 [US5] Menu « Corriger » de la fiche et des sessions dans `crates/ui/src/screens/game.rs`, entrée « Séparer <jeu> » ; relecture des trois relecteurs

---

## Phase 8 : User Story 6, retrouver mon historique passé (P3)

### L24 · Import du temps antérieur (issue #65)

- [x] T068 [P] [US6] Tests sur `tests/fixtures/` : temps Steam (`localconfig.vdf`), GOG Galaxy, Lutris (`pga.db`), Heroic ; launcher illisible ignoré sans erreur
- [x] T069 [US6] `prior_playtime` de chaque catalogue et import unique au premier lancement, marqué dans `app_state` (`prior_time_imported_at`) pour ne jamais être refait, même après « Tout effacer » (FR-032), dans `crates/agent/src/import.rs`

---

## Phase 9 : User Story 7, exporter et effacer mes données (P3)

### L25 · Export CSV et JSON (issue #66)

- [x] T070 [P] [US7] Tests : export relu et comparé à la base, jeu résolu après fusion, sessions en attente d'effacement exclues (contracts/export.md)
- [x] T071 [US7] Export dans `crates/store/src/export.rs` et bouton « Exporter » des Réglages (FR-031)

### L26 · Tout effacer (issue #67)

- [x] T072 [P] [US7] Test : après effacement, plus aucune donnée hors `setting` et `app_state`, cache de jaquettes vidé (FR-026)
- [x] T073 [US7] Commande `wipe_all`, seule fenêtre de confirmation de l'app et écran d'après, dans `crates/agent/src/commands.rs` et `crates/ui/src/screens/settings.rs`

---

## Phase 10 : Finitions et mesures

### L27 · Banc de sobriété de l'agent (issue #68)

- [x] T074 Banc reproductible dans `benches/agent_idle.rs` : une heure de jeu simulée, CPU, mémoire résidente, réveils par minute, écritures en base ; garde-fous par comptage en CI ; résultats dans `docs/perf/` (SC-006)

### L28 · Mesure du panel de détection (issue #69)

- [ ] T075a Sur un vrai Windows, exporter le registre et les manifestes des launchers de T026 (Epic, GOG, Battle.net, EA, Ubisoft), puis, sous Linux et macOS, les fichiers de Lutris, Heroic et de l'App Store (T028), remplacer les fichiers reconstitués par des copies anonymisées, et corriger les catalogues et research.md R7 si le format réel diffère (en particulier EA et Battle.net : vérifier aussi que l'anti-triche d'EA n'est pas pris pour un jeu, et l'encodage des manifestes d'Epic)
- [ ] T075 Outil `crates/launchers/examples/panel.rs` qui rejoue le panel et le corpus de l'issue #6 et sort le taux de jeux bien nommés et la liste des faux positifs (SC-001, SC-002)

### L29 · Installation et mises à jour par Velopack

- [x] T077 `crates/agent/src/install.rs` : télécharger la nouvelle version, l'installer quand personne ne se sert de l'app, retirer le démarrage automatique à la désinstallation (FR-016, FR-038, research.md R15)
- [x] T078 Commande `install_update`, champ `update_ready` et bouton « Installer la version X » (contracts/ipc.md)
- [x] T079 Route `/updates/` du relais (contracts/proxy.md)
- [x] T080 `scripts/release.sh`, `crates/notices` et le workflow Release (contracts/packaging.md)
- [ ] T081 Sur un vrai bureau Linux, lancer l'AppImage, la mettre à jour, la déplacer, puis la supprimer
- [ ] T082 Publier la première version, à la main, une fois le relais déployé

### Avant la version

- [ ] T076 Rejouer à la main les scénarios **machine** de quickstart.md sur Windows, macOS et Linux (X11 et Wayland)

---

## Dépendances et ordre d'exécution

- **Phase 1** (L01) : aucune dépendance.
- **Phase 2** (L02, L03) : après L01 ; bloque toutes les stories. L02 et L03 peuvent avancer en parallèle.
- **US1** : L04, L05 et L06 après la phase 2, en parallèle ; L07 et L08 après L06 (même trait) ; L09, L10 et L11 après L03, en parallèle ; L12 après L04, L05 et au moins un adaptateur. L05 dépend aussi du panel de l'issue #6.
- **US2** : L13 après L01 ; L14 après L12 et L13 ; L15 après L12 ; L16 indépendant après L03.
- **US3** : après L14 (navigation). L19 après L16 (même client HTTP).
- **US4** : après L14.
- **US5** : après L12 et L18 (le menu « Corriger » vit dans la fiche).
- **US6** : après L06 à L08.
- **US7** : après L19 (écran Réglages).
- **Finitions** : L27 dès L12 ; L28 dès L05 et le panel.

À l'intérieur d'un lot : tests d'abord, puis requêtes ou logique, puis interface.

## Exemple de parallélisme (US1)

```text
Ensemble, une fois la phase 2 finie :
  L04 Moteur de suivi       (crates/core/src/tracker.rs)
  L05 Classement            (crates/core/src/classify.rs)
  L06 Catalogue Steam       (crates/launchers/src/steam.rs)
  L09 / L10 / L11 Adaptateurs Windows, macOS, Linux (crates/platform/src/<os>/)
```

## Stratégie

1. **Produit minimal** : phases 1 et 2, puis US1 et US2. À ce stade, l'app suit les jeux et l'accueil les montre : c'est le produit utilisable que décrit la spec.
2. **Profondeur** : US3, US4, US5, dans cet ordre.
3. **Confort** : US6 et US7.
4. Chaque lot se fusionne seul, CI verte sur les trois OS ; un passage performance par jour dès que L12 existe.

## Lots et issues

Les issues ont été ouvertes par vagues : celles des phases 1 à 4 d'abord, puis celles des phases 5 à 10 à la fin de la vague P1. L'epic #8 les liste dans cet ordre.

| Lot | Titre | Story | Issue |
| --- | --- | --- | --- |
| L01 | Squelette du workspace et fenêtre GPUI | Mise en place | #5 |
| L02 | Stockage SQLite et migrations | Fondations | #12 |
| L03 | Frontières OS, sources factices et protocole | Fondations | #13 |
| L04 | Moteur de suivi et mesure du temps | US1 | #14 |
| L05 | Classement des programmes | US1 | #15 |
| L06 | Catalogue Steam | US1 | #16 |
| L07 | Catalogues Windows | US1 | #17 |
| L08 | Catalogues Linux et macOS | US1 | #18 |
| L09 | Adaptateurs Windows | US1 | #19 |
| L10 | Adaptateurs macOS | US1 | #20 |
| L11 | Adaptateurs Linux | US1 | #21 |
| L12 | Agent en arrière-plan | US1 | #22 |
| L13 | Socle de l'interface | US2 | #23 |
| L14 | Écran d'accueil | US2 | #24 |
| L15 | Zone de notification et popover | US2 | #25 |
| L16 | Vérification de mise à jour | US2 | #26 |
| L17 | Onglet Jeux | US3 | #58 |
| L18 | Fiche d'un jeu | US3 | #59 |
| L19 | Jaquettes, noms officiels, Accès à Internet | US3 | #60 |
| L20 | Calendrier et journée | US4 | #61 |
| L21 | Comparaison de périodes | US4 | #62 |
| L22 | Programmes non reconnus et écartés | US5 | #63 |
| L23 | Renommer, fusionner, séparer, supprimer | US5 | #64 |
| L24 | Import du temps antérieur | US6 | #65 |
| L25 | Export CSV et JSON | US7 | #66 |
| L26 | Tout effacer | US7 | #67 |
| L27 | Banc de sobriété de l'agent | Finitions | #68 |
| L28 | Mesure du panel de détection | Finitions | #69 |
| L29 | Installation et mises à jour par Velopack | Finitions | |
