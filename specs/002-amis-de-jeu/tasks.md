---
description: "Tâches de la fonctionnalité Amis de jeu"
---

# Tâches : Amis de jeu

**Entrée** : [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)

**Format** : `[ID] [P?] [Story] Description`. `[P]` : parallélisable (autre fichier, aucune dépendance). Une case cochée est faite et vérifiée par ses tests.

**Contraintes** : aucun nom ni identifiant d'ami dans un journal ou un test ; textes dans les deux catalogues ; règles de DESIGN.md.

## Phase 1 : Mise en place

- [x] T001 Ajouter la fonction `Win32_System_LibraryLoader` de `windows-sys` dans `crates/platform/Cargo.toml`

## Phase 2 : Fondations (bloquant)

- [x] T002 Écrire `Place`, `Tie::between`, `Friend` et `Reading` dans `crates/core/src/friends.rs`, avec la table de vérité de « Ce que vaut un relevé » (data-model.md) en test
- [x] T003 Écrire la migration `crates/store/src/migrations/0005_friends.sql` et la déclarer dans `crates/store/src/lib.rs` : `friend.launcher`, `friend.external_id`, `friend.name`, `session_friend.together_ms`, `session_friend.possible_ms`, `session.placed_ms`, selon data-model.md

**Point de contrôle** : la migration passe sur une copie de vraies données sans changer un total (principe VII).

## Phase 3 : User Story 1, mes parties entre amis se notent seules (P1) 🎯 MVP

**But** : un ami dans ma partie est noté sur la session. **Test indépendant** : jouer, exporter, le retrouver.

- [x] T004 [P] [US1] Lire les amis auprès du client Steam dans `crates/platform/src/windows/steam.rs` (research.md R1 et R3), avec un test ignoré contre le vrai client
- [x] T005 [P] [US1] Écrire `Store::add_friends` et `Store::steam_apps` dans `crates/store/src/friends.rs` ; règle de `friend.name` : data-model.md
- [x] T006 [US1] Faire un relevé par minute dans un processus à part, `crates/agent/src/friends.rs`, selon contracts/releve.md ; temps actif seulement (research.md R4)
- [x] T007 [US1] Brancher `--steam-friends` dans `crates/app/src/main.rs`, et `poll_friends` dans `crates/agent/src/run.rs` et `crates/agent/src/lib.rs` ; test avec un jeu connu par son seul chemin
- [ ] T008 [US1] Jouer 10 minutes dans la partie d'un ami avec le build perso et suivre `specs/002-amis-de-jeu/quickstart.md`, « En jouant »

## Phase 4 : User Story 2, je retrouve avec qui j'ai joué (P1) 🎯 MVP

**But** : les noms sur la fiche et dans l'Historique. **Test indépendant** : un historique connu.

- [x] T009 [US2] Lire les amis d'une session et d'un jeu dans `crates/store/src/friends.rs`, `crates/store/src/game_detail.rs` et `crates/store/src/history.rs`
- [x] T010 [P] [US2] Ajouter les textes de contracts/ecrans.md à `crates/ui/locales/fr/main.ftl`, `crates/ui/locales/en/main.ftl` et `crates/ui/src/i18n.rs`
- [x] T011 [US2] Écrire « avec … » après les heures dans `crates/ui/src/friends.rs`, pour `crates/ui/src/screens/game.rs` et `crates/ui/src/screens/history/parts.rs`
- [x] T012 [US2] Écrire le bloc « Amis » dans `crates/ui/src/screens/game/friends.rs`
- [x] T013 [US2] Faire relire le design (Designer, UX Writer, captures à 820, 1120 et 1600 px) et décrire les ajouts dans `docs/design/design-system.md`

## Phase 5 : User Story 3, ces données restent à moi (P1)

**But** : les amis suivent leurs sessions, et leur identité ne part jamais seule. **Test indépendant** : supprimer, annuler, exporter, tout effacer.

- [x] T014 [P] [US3] Additionner les amis de deux sessions réunies dans `crates/store/src/coalesce.rs`
- [x] T015 [P] [US3] Oublier les amis que plus rien ne cite dans `crates/store/src/purge.rs`, et vider les tables dans `crates/store/src/wipe.rs`
- [x] T016 [P] [US3] Exporter les amis dans `crates/store/src/export.rs`, selon `specs/001-suivi-temps-de-jeu/contracts/export.md`
- [x] T017 [P] [US3] Remplacer noms et identifiants des amis par un numéro dans la copie du build perso dans `crates/store/src/perso.rs` et `crates/agent/src/perso/reports.rs`

## Phase 6 : Finitions

- [x] T018 [P] Documenter l'essai dans `docs/perso.md` et la note dans `changes/amis-de-jeu.md`
- [x] T019 Passer `cargo fmt`, `cargo clippy` et `cargo test` sur l'espace de travail et la fonction `perso`
- [ ] T020 Mesurer SC-003 avec un jeu Steam lancé (`specs/002-amis-de-jeu/quickstart.md`, « Sobriété »)
- [ ] T021 Après deux semaines, juger SC-001 et SC-002 et décider de la suite (`specs/002-amis-de-jeu/spec.md`, « Avant une version publique »)

## Dépendances

T002 et T003 d'abord. US1 et US2 se font ensuite en parallèle : US2 se teste avec des relevés écrits en base. US3 dépend de T003 et T005. T008, T020 et T021 demandent de jouer : ils restent au mainteneur.

**Exemple de parallélisme** : T004, T005 et T010 ; puis T014 à T017.

## Stratégie

US1 et US2 forment le produit minimal. US3 est livrée avec elles : on ne garde pas des noms sans savoir les effacer.
