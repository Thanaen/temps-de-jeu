# Temps de Jeu

App de bureau Blood/Blood UI (Windows, macOS, Linux) qui mesure le temps de jeu en local. Un exécutable, deux processus : l'agent de suivi et l'interface. Le [README](README.md) décrit les paquets et comment construire.

## Avant de coder

- Blood est récent : ne pas deviner une API. Lire [docs/blood.md](docs/blood.md), puis le skill Blood installé avec le compilateur (`share/blood/skill/SKILL.md`) ou `blood guide`, et chercher avec `blood map --sig` et `blood show`.
- Lire la [constitution](.specify/memory/constitution.md) avant de changer un comportement de l'app : elle prime sur les autres pratiques du projet.
- Lire [DESIGN.md](DESIGN.md) avant de toucher à un écran ou à un texte affiché, et la méthode de [docs/perf/README.md](docs/perf/README.md) avant une optimisation.
- Si un changement contredit un document de `specs/001-suivi-temps-de-jeu/` (exigence, contrat, modèle de données, choix de `research.md`), mettre ce document à jour dans la même PR.

## Lancer sans risque

Définir `TDJ_DATA_DIR` et `TDJ_IPC_ENDPOINT` (exemple dans le README) avant de lancer l'app : sans elles, l'app écrit dans la vraie base de l'utilisateur et s'inscrit au démarrage de sa session.

## Vérifier

```sh
blood check
blood lint
blood test                                            # ou un seul paquet : blood test pkg/store
blood build temps_de_jeu.main -o target/temps-de-jeu  # puis lancer target/temps-de-jeu
```

`blood fmt` n'existe pas : suivre la mise en forme du fichier voisin. La CI et Pullfrog installent Blood avec l'action `.github/actions/blood`.

Le shell de Pullfrog arrête une commande au bout de 30 s, 120 s au plus : lancer `blood test` et `blood build` avec `background: true`. Chaque commande y a ses propres processus : lancer l'app et la regarder dans une seule, sous un écran virtuel.

```sh
TDJ_DATA_DIR=/tmp/tdj TDJ_IPC_ENDPOINT=/tmp/tdj.sock dbus-run-session -- xvfb-run -a sh -c \
  'timeout 10 target/temps-de-jeu & sleep 6; import -window root /tmp/ecran.png; wait'
```

Une ligne « lecture de la base : agent injoignable » au démarrage est normale : la première lecture part avant que l'agent lancé ait ouvert son socket, puis elle est refaite.

La CI construit aussi le build perso (`temps_de_jeu.perso.main`, sous Windows) et teste le relais de `proxy/`, un espace de travail Blood à part : si le changement y touche, lancer les commandes correspondantes de `.github/workflows/ci.yml`. Un passage sur un OS n'exécute pas le code propre aux deux autres : dire dans la PR ce qui n'a pas été essayé.

## Pièges

- `.claude/skills/speckit-*`, `.specify/scripts/` et `.specify/templates/` sont générés par Spec Kit. Ne pas les modifier à la main : un fichier modifié bloque ou manque la mise à jour suivante.
- `pkg/ui/theme/theme.blood` et `docs/design/tokens.json` sont générés : modifier les sources de `docs/design/maquettes/src/`, puis régénérer (commande dans `docs/design/maquettes/README.md`).
- Une migration de `pkg/store/migrations/` déjà fusionnée ne se modifie plus : en ajouter une nouvelle, la déclarer dans `MIGRATIONS` (`pkg/store/database.blood`) et poser sa copie figée dans `pkg/store/testdata/migrations/`.
- Un texte affiché est une fonction de `pkg/ui/logic/text_*.blood`, avec un `match` sur la langue : un texte oublié dans une langue ne compile pas. Seule exception : le champ de retour du build perso, en français seulement.
- L'app parle elle-même le contrat de Velopack (`pkg/update`). La version de `vpk` est épinglée dans `.github/workflows/release.yml` : la changer demande de revérifier ce contrat. L'identifiant `Thanaen.TempsDeJeu` et les canaux ne changent plus (`contracts/packaging.md`).
- Après un changement de manifeste, lancer `blood pkg lock` et garder `package.lock` dans le même commit. Sous Windows, il faut un Git plus ancien que 2.56 (`docs/blood.md`).
- `scripts/set-version.sh` écrit le numéro de version dans les sources : le lancer sur une copie jetable du dépôt.

## PR

- Documentation, commentaires, issues et PR en français ; identifiants et noms de tests en anglais.
- Titre `type(portée): résumé`. Si la PR n'a qu'un commit, lui donner le même titre : GitHub le reprend au squash.
- Une PR `feat`, `fix` ou `perf` ajoute une note dans `changes/` (format dans `changes/README.md`), sinon la CI échoue.
