# Build perso

Le mainteneur se sert de l'app au quotidien dans un build à part, qui se met à jour seul et lui envoie ses données et ses retours, dans un dépôt privé que lui seul lit. Ce build n'est jamais publié ici ; il a son propre exécutable, `temps_de_jeu.perso.main` (`app/perso`). L'exécutable public ne dépend ni de `tdj.perso` ni de `tdj.perso_net` : FR-030 reste vrai pour lui. Il s'installe à la main et se met à jour comme ci-dessous, sans Velopack, qui ne sert qu'aux versions publiques (research.md R15).

## Mise à jour

- L'agent cherche toutes les heures une version plus récente dans un dépôt GitHub privé (`pkg/perso/updates.blood`). Il la télécharge, vérifie l'empreinte SHA-256 que GitHub donne pour le fichier, et la pose dans `perso/versions/` du dossier de données.
- L'app lit ses polices dans `fonts/`, à côté de l'exécutable. La même recherche y pose celles de `fonts.zip` qui manquent ou qui diffèrent (`pkg/perso/fonts.blood`) : l'installation que laisse l'app d'avant, qui ne télécharge que l'exécutable, les reçoit ainsi au premier lancement de la nouvelle. Le paquet reste dans `perso/` et n'est téléchargé que si son empreinte change.
- Dès qu'aucune session n'est ouverte, il garde une copie de son exécutable (`perso/versions/precedent`), le remplace par la nouvelle version, lance le nouvel agent (`--agent --restart`) puis s'arrête. Le nouvel agent attend jusqu'à 30 s que l'ancien ait rendu le socket.
- En cas d'échec, l'agent continue sur l'ancienne version, et l'exécutable sur le disque reste utilisable : la copie le remet en place si le remplacement l'a laissé vide.

## Données et retours

`pkg/perso/reports.blood` :

- Une fois par jour, une copie de la base où un numéro remplace le nom et l'identifiant Steam des amis de jeu, qui ne quittent jamais la machine, le journal de l'agent et `infos.json` (numéro de build, version, système) partent en un seul commit dans `donnees/` de la branche `main` du dépôt privé.
- Réglages gagne un champ « Envoyer un retour ». Le texte est déposé dans `perso/retours` du dossier de données ; l'agent en fait une issue du dépôt privé dans la minute, puis supprime le fichier.
- Un retour peut porter jusqu'à 10 captures d'écran : « Coller une capture » prend l'image du presse-papiers, « Joindre une image… » une image du disque (PNG, JPEG, GIF, WebP, ou BMP converti en PNG ; 20 Mio au plus chacune). Chaque retour est un dossier `perso/retours/<heure>/` (le texte et les images), écrit sous un nom provisoire puis renommé d'un coup. L'agent écrit les images en un commit sous `retours/<heure>/` du dépôt privé avant d'ouvrir l'issue, qui les affiche par leur lien `?raw=true` : visible de qui peut lire le dépôt, et de personne d'autre. Une fois ce commit fait, le retour en garde la marque : un nouvel essai, si l'issue échoue, ne renvoie pas les images.
- Le journal (`perso/agent.log`, 1 Mio au plus, puis `agent.log.1`) reçoit les erreurs de l'agent, qui n'a pas de sortie d'erreur visible, et la trace d'un plantage.
- L'agent copie la base entre deux sondages (`tdj.store.anonymous_copy`), parce qu'il est seul à l'ouvrir : le suivi attend la fin de la copie. L'envoi, lui, se fait dans un autre fil.
- Après un échec, l'envoi attend 15 minutes avant de réessayer. Si GitHub crée l'issue mais que sa réponse se perd, le retour repart au prochain essai : il peut alors apparaître deux fois. Un retour est coupé à 60 000 caractères, sous la limite des issues de GitHub.
- Le dépôt privé garde une copie de la base par jour dans son historique : il grandit d'autant.
- Réglages n'affiche le champ que si `perso.toml` est présent.

## Amis de jeu

En essai dans ce build seulement ([specs/002-amis-de-jeu](../specs/002-amis-de-jeu/spec.md)) : pendant un jeu Steam, l'agent relève une fois par minute les amis présents dans la même partie. Pour cela, l'exécutable perso se relance avec `--steam-friends`, sous Windows seulement ; l'exécutable public ne connaît pas cet argument. Cela ne passe pas par Internet et ne dépend ni de `perso.toml` ni de « Accès à Internet ».

L'essai se juge sur la copie envoyée : elle garde le temps passé avec chaque ami (`session_friend`), sous le nom « ami 1 », « ami 2 », et `session.placed_ms`, à comparer à `active_ms` pour savoir quels jeux sont couverts (un minimum : les pauses en retirent). Un relevé faux ou manquant se signale par « Envoyer un retour » ; une capture de la fiche montre, elle, les vrais noms.

## Quand il ne se passe rien

Ni mise à jour ni envoi si « Accès à Internet » est coupé (FR-036), si l'exécutable n'a pas de numéro de build (`BUILD` dans `app/perso/build.blood`, à 0 dans le dépôt et posé par la CI), si `TDJ_DATA_DIR` désigne un dossier de test, ou si `perso.toml` manque.

## `perso.toml`

Posé à la main dans le dossier de données (`%LOCALAPPDATA%\Temps de Jeu` sous Windows). Il ne quitte jamais la machine.

Sous Windows, ne pas le poser depuis un programme lancé par une app empaquetée (MSIX) qui virtualise `%LOCALAPPDATA%`, comme l'app de bureau d'un assistant : il atterrit dans une copie propre à cette app (`%LOCALAPPDATA%\Packages\<app>\LocalCache\Local\...`), que Temps de Jeu ne voit pas, et le build se comporte comme un build public, sans champ de retour ni envoi. L'explorateur de fichiers, ou un script qu'il lance, écrit au bon endroit.

```toml
repo = "propriétaire/dépôt-privé"
token = "jeton GitHub limité à ce dépôt"
```

Le jeton est un jeton à accès fin, limité au seul dépôt privé, avec le contenu (versions et données) et les issues (retours) en lecture et écriture. Ce droit d'écriture permet aussi de publier une version : qui lit ce fichier peut faire installer un exécutable à l'app. Il reste donc sur la machine, hors de toute sauvegarde partagée. Une erreur de lecture de `perso.toml` est notée sans le détail, qui recopierait la ligne fautive, peut-être celle du jeton.

## Compilation

`.github/workflows/perso.yml` tourne sur GitHub, qui a des machines Windows. Il part quand TanStack Source y copie main, donc une fois la CI de main réussie ([forge.md](forge.md)). Il compile l'exécutable Windows du commit validé, s'il est encore en tête de main, et le publie dans le dépôt privé sous l'étiquette `perso-<numéro de build>`, en gardant les cinq dernières versions. L'app télécharge l'exécutable, `temps-de-jeu.exe`, et les polices, `fonts.zip`. `TempsDeJeu-perso.zip` réunit les deux : il sert à la première installation. Il ne fait rien sans les secrets `PERSO_REPO` (`propriétaire/nom`) et `PERSO_TOKEN` (jeton à accès fin limité à ce dépôt, contenu en lecture et écriture). Seules l'étape qui vérifie leur présence et celle qui publie les reçoivent.

Le numéro de build est celui du workflow : recréer le workflow le remettrait à 1, et l'app installée ne verrait plus de version plus récente. Le dépôt privé doit avoir au moins un commit.

## Essai local

Sur une copie jetable du dépôt, car `set-version.sh` écrit les numéros dans les sources :

```sh
bash scripts/set-version.sh "$(bash scripts/release-version.sh)" 1
blood build temps_de_jeu.perso.main -o target/temps-de-jeu.exe
```

L'adresse de l'API de GitHub est fixe : un essai complet passe par le dépôt privé de `perso.toml`.
