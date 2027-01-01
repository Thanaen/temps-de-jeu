# Où vit le projet

Le code, les issues, les PR, la CI et les versions sont sur [TanStack Source](https://source.tanstack.com/@Thanaen/temps-de-jeu). On s'en sert avec `src`, qui reprend les commandes de `gh`.

[GitHub](https://github.com/Thanaen/temps-de-jeu) garde deux rôles :

- **Une copie en lecture seule** de main et des étiquettes. Vercel en déploie le relais.
- **Des machines Windows et macOS**, que Source n'a pas.

## Ce qui tourne où

| Workflow | Où | Rôle |
| --- | --- | --- |
| `.source/workflows/ci.ts` | Source | essaie chaque PR et main : Linux et le relais chez Source, le reste par `machines.yml` |
| `.source/workflows/note.ts` | Source | demande une note dans `changes/` |
| `.source/workflows/release.ts` | Source | publie une version ([contrat](../specs/001-suivi-temps-de-jeu/contracts/packaging.md)) |
| `.source/workflows/miroir.ts` | Source | copie main vers GitHub une fois sa CI réussie, et les étiquettes |
| `.github/workflows/machines.yml` | GitHub | essais Windows et macOS, image du relais, paquet Windows |
| `.github/workflows/perso.yml` | GitHub | [build perso](perso.md), à chaque copie de main |

## Les machines de GitHub

`.source/machines.ts` lance `machines.yml`, qui va chercher le commit sur Source, puis lit son résultat. Chaque essai porte l'empreinte du code : la fusion d'une PR à jour reprend le résultat de la PR, et un changement de documentation n'essaie rien de nouveau. Un essai raté se refait en relançant toute la CI (`src run rerun <run>`).

GitHub exécute le `machines.yml` de sa copie de main : une PR qui le modifie ne l'essaie pas. Les scripts et l'action `.github/actions/blood`, eux, viennent du commit essayé. Si ce fichier casse une fois copié, la CI échoue et sa correction n'est plus copiée d'elle-même : fusionner la correction, puis `src workflow run miroir.ts`.

Une PR venue d'un autre dépôt n'a pas accès aux machines de GitHub, et ne peut donc pas fusionner telle quelle : la relire, puis pousser son commit sur une branche du dépôt.

## Réglages de Source

main demande une PR à jour, fusionnée en squash, avec `ci/linux`, `ci/relais`, `ci/machines` et `note/note` verts (`src ci rule list`). Sans cette règle, un run de main n'est pas protégé : ni la copie ni la publication ne partent. Les étiquettes `v*` ne se créent que par la publication.

## Secrets

| Secret | Environnement | Jeton GitHub, limité à ce dépôt |
| --- | --- | --- |
| `GITHUB_ACTIONS_TOKEN` | `machines` | Actions en lecture et écriture : lancer un essai et lire son résultat, PR comprises |
| `GITHUB_MIRROR_TOKEN` | `production` | Contents et Workflows en lecture et écriture : copier main et les étiquettes |

Ils sont séparés parce qu'une PR se sert du premier : il ne permet pas d'écrire dans la copie, donc ni dans le build perso ni dans le relais. Quand l'un expire, la CI ou la copie échoue avec une erreur 401 ou 403 : en créer un autre, puis `src secret set <nom> --env <environnement>`.
