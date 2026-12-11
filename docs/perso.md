# Build perso

Le mainteneur se sert de l'app au quotidien dans un build à part, qui se met à jour seul. Ce build n'est jamais publié ici ; il est compilé avec la fonction Cargo `perso`, éteinte par défaut. Un build public ne compile aucune de ses lignes : FR-030 reste vrai pour lui.

## Mise à jour

- L'agent cherche toutes les heures une version plus récente dans un dépôt GitHub privé (`crates/agent/src/perso/channel.rs`). Il la télécharge, vérifie l'empreinte SHA-256 que GitHub donne pour le fichier, et la pose dans `perso/` du dossier de données.
- Dès qu'aucune session n'est ouverte, il garde une copie de son exécutable (`perso/precedent`), le remplace par la nouvelle version, lance le nouvel agent (`--agent --restart`) puis s'arrête. Le nouvel agent attend jusqu'à 30 s que l'ancien ait rendu le socket.
- En cas d'échec, l'agent continue sur l'ancienne version, et l'exécutable sur le disque reste utilisable : la copie le remet en place si le remplacement l'a laissé vide.
- Rien ne se passe si « Accès à Internet » est coupé (FR-036), si l'exécutable n'a pas de numéro de build (`TDJ_PERSO_BUILD`, posé par la CI), si `TDJ_DATA_DIR` désigne un dossier de test, ou si `perso.toml` manque.

## `perso.toml`

Posé à la main dans le dossier de données (`%LOCALAPPDATA%\Temps de Jeu` sous Windows). Il ne quitte jamais la machine.

```toml
repo = "propriétaire/dépôt-privé"
token = "jeton GitHub limité à ce dépôt"
```

Le jeton est un jeton à accès fin, limité au seul dépôt privé. Lire les versions demande l'accès en lecture au contenu.

## Compilation

`.github/workflows/perso.yml` part quand la CI de main a réussi. Il compile l'exécutable Windows du commit validé et le publie dans le dépôt privé sous l'étiquette `perso-<numéro de build>`, en gardant les cinq dernières versions. Il ne fait rien sans les secrets `PERSO_REPO` (`propriétaire/nom`) et `PERSO_TOKEN` (jeton à accès fin limité à ce dépôt, contenu en lecture et écriture). Seules l'étape qui vérifie leur présence et celle qui publie les reçoivent.

Le numéro de build est celui du workflow : recréer le workflow le remettrait à 1, et l'app installée ne verrait plus de version plus récente. Le dépôt privé doit avoir au moins un commit.

## Essai local

```sh
TDJ_PERSO_BUILD=1 cargo build -p temps-de-jeu --features perso
```

Une clé `api = "http://127.0.0.1:<port>"` dans `perso.toml` remplace l'adresse du dépôt dans l'API de GitHub par un serveur local qui sert `/releases/latest` et l'exécutable.
