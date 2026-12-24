# Guide de validation : Suivi automatique du temps de jeu

**Plan** : [plan.md](plan.md) · **Spec** : [spec.md](spec.md)

Ce guide dit comment construire l'app et comment prouver, scénario par scénario, qu'elle fait ce que la spec demande. Il renvoie aux contrats et au modèle de données au lieu de les répéter.

## Prérequis

- Rust stable (la version minimale est celle qu'exige la version épinglée de GPUI ; voir `rust-version` dans `Cargo.toml`).
- Linux : les paquets de développement listés dans `.github/workflows/ci.yml` (xkbcommon, Wayland, Vulkan, fontconfig…).
- macOS 13 ou plus ; Windows 10 ou plus. Aucun droit administrateur.

## Construire et vérifier

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run -p temps-de-jeu            # interface (démarre l'agent s'il ne tourne pas)
cargo run -p temps-de-jeu -- --agent # agent seul, au premier plan, journal sur la sortie d'erreur
```

Variables utiles pendant le développement : `TDJ_DATA_DIR=<dossier>` pour travailler sur une base jetable au lieu de la base de l'utilisateur, et `TDJ_IPC_ENDPOINT=<dossier>/temps-de-jeu.sock` (`\\.\pipe\<nom>` sous Windows) pour un agent et une fenêtre à part. Sans cette seconde variable, l'interface lancée rejoint l'agent de l'app installée et, si sa fenêtre est ouverte, la ramène au premier plan au lieu d'ouvrir la sienne (contracts/ipc.md, « Fenêtre principale »).

## Scénarios de validation

Les tests automatisés couvrent le cœur ; les scénarios marqués **machine** se rejouent à la main sur chaque OS avant une version.

| Scénario | Comment le prouver | Attendu |
| --- | --- | --- |
| US 1 · détection sans réglage | **machine** : base vide, lancer l'app une fois, la fermer, lancer un jeu Steam, un jeu d'un autre launcher, un jeu installé à la main | trois sessions sous le bon nom en moins de 30 s chacune (FR-005) ; temps lancé juste à la minute (SC-003) |
| US 1 · faux positifs | **machine** : une journée de navigation, développement, bureautique et vidéo en plein écran | aucune session de jeu (SC-002) ; tests du cœur sur le corpus de l'issue #6 |
| US 1 · arrêt brutal | test d'intégration : tuer l'agent pendant une session simulée, le relancer | perte d'au plus une minute, session close au dernier point de contrôle (FR-007) |
| US 1 · redémarrage | **machine** : redémarrer, lancer un jeu sans ouvrir l'app | la session existe (FR-001) |
| Cas limites de mesure | tests du cœur par scénario : inactivité, manette, deux jeux, veille, minuit, changement d'heure, Wayland | FR-050 à FR-056 respectés |
| US 2 · accueil | test d'interface avec un historique connu | temps du jour, de la semaine, classement exacts ; lisibles en moins de 3 s (SC-005) |
| US 2 · zone de notification | **machine** sur chaque OS, et GNOME sans extension | popover ou menu avec jeu en cours et temps du jour ; sans zone, l'app reste utilisable (FR-014) |
| US 3 · bibliothèque et fiche | test d'interface et requêtes sur une base de démonstration | tris, recherche, chiffres de la fiche exacts (FR-011, FR-013) |
| US 3 · hors ligne | réglage « Accès à Internet » coupé, observer le trafic | aucune requête ; fiche complète avec visuel de remplacement (FR-036, SC-008) |
| US 4 · historique | requêtes sur trois mois de données générées | calendrier, comparaison coupée à l'heure (FR-012), session à cheval sur minuit (FR-054) |
| US 5 · corrections | tests de bout en bout via [contracts/ipc.md](contracts/ipc.md) | chaque correction en 2 interactions au plus (SC-007) ; annulation pendant 8 s ; effets du tableau de [data-model.md](data-model.md) |
| US 6 · import | catalogues sur `tests/fixtures/` | temps antérieur par jeu, à part, une seule fois (FR-032) |
| US 7 · export et effacement | export relu et comparé à la base ; « Tout effacer » puis inspection du dossier de données | fichiers conformes à [contracts/export.md](contracts/export.md) ; il ne reste que les réglages (FR-026) |
| Installation et mise à jour | **machine** : construire deux versions de suite ([contracts/packaging.md](contracts/packaging.md), « Essayer sans publier »), installer la première, laisser l'agent trouver la seconde | bouton « Installer la version X » ; rien ne s'installe pendant une session ; historique intact après mise à jour et désinstallation (FR-038) |
| Sobriété | banc de `crates/agent/benches/` sur une heure simulée, puis **machine** sur une heure de jeu réelle | moins de 1 % d'un cœur et de 50 Mo résidents fenêtre fermée (SC-006) |
| Détection | panel de 50 jeux de l'issue #6 | au moins 95 % de jeux bien nommés (SC-001) |
