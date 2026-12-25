# Temps de Jeu

App de bureau Rust/GPUI (Windows, macOS, Linux) qui mesure le temps de jeu en local. Un exécutable, deux processus : l'agent de suivi et l'interface. Le [README](README.md) décrit les crates et comment construire.

## Avant de coder

- Lire la [constitution](.specify/memory/constitution.md) avant de changer un comportement de l'app : elle prime sur les autres pratiques du projet.
- Lire [DESIGN.md](DESIGN.md) avant de toucher à un écran ou à un texte affiché, et la méthode de [docs/perf/README.md](docs/perf/README.md) avant une optimisation.
- Si un changement contredit un document de `specs/001-suivi-temps-de-jeu/` (exigence, contrat, modèle de données, choix de `research.md`), mettre ce document à jour dans la même PR.

## Lancer sans risque

Définir `TDJ_DATA_DIR` et `TDJ_IPC_ENDPOINT` (exemple dans le README) avant tout `cargo run` : sans elles, l'app écrit dans la vraie base de l'utilisateur et s'inscrit au démarrage de sa session.

## Vérifier

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

La CI teste aussi la fonction Cargo `perso` (sous Windows) et le relais Go de `proxy/` : si le changement y touche, lancer les commandes correspondantes de `.github/workflows/ci.yml`. Un passage sous Linux ne compile pas le code propre à Windows et à macOS : dire dans la PR ce qui n'a pas été essayé.

## Pièges

- `.claude/skills/speckit-*`, `.specify/scripts/` et `.specify/templates/` sont générés par Spec Kit. Ne pas les modifier à la main : un fichier modifié bloque ou manque la mise à jour suivante.
- `docs/design/theme.rs` et `docs/design/tokens.json` sont générés, et l'app compile `theme.rs` : modifier les sources de `docs/design/maquettes/src/`, puis régénérer (commande dans `docs/design/maquettes/README.md`).
- Une migration de `crates/store/src/migrations/` déjà fusionnée ne se modifie plus : en ajouter une nouvelle et la déclarer dans `crates/store/src/lib.rs`.
- Tout texte affiché existe dans les deux catalogues, `crates/ui/locales/fr/main.ftl` et `crates/ui/locales/en/main.ftl`. Seule exception : le champ de retour du build `perso`, en français seulement.
- `vpk` installe les mises à jour avec la version de la crate `velopack` : le workflow Release la lit dans `Cargo.lock`, un essai local doit installer la même. L'identifiant `Thanaen.TempsDeJeu` et les canaux ne changent plus (`contracts/packaging.md`).

## PR

- Documentation, commentaires, issues et PR en français ; identifiants et noms de tests en anglais.
- Titre `type(portée): résumé`. Si la PR n'a qu'un commit, lui donner le même titre : GitHub le reprend au squash.
- Une PR `feat`, `fix` ou `perf` ajoute une note dans `changes/` (format dans `changes/README.md`), sinon la CI échoue.
