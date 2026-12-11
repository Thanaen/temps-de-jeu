# Temps de Jeu

Une application de bureau qui suit automatiquement le temps de jeu sur la machine et permet de consulter ses statistiques. Zéro configuration : on l'installe, on joue, elle s'occupe du reste.

- **Automatique** : reconnaît les jeux des principaux launchers, et ceux lancés sans launcher, sans rien régler.
- **Locale et privée** : les données restent sur la machine, sans compte ni télémétrie.
- **Native et multi-OS** : Windows, macOS et Linux, en Rust avec GPUI.
- **Un outil de mesure, rien d'autre** : elle observe et analyse, elle ne limite ni ne bloque rien.

## État du projet

Le projet en est à la conception. Il n'y a pas encore de code.

Le développement suit [spec-kit](https://github.com/github/spec-kit) :

- [Constitution](.specify/memory/constitution.md) : les principes du projet.
- [Spécification fonctionnelle](specs/001-suivi-temps-de-jeu/spec.md) : ce que fait l'app en v1.

### Reprendre le travail de spécification

spec-kit garde la « fonctionnalité en cours » dans un fichier local à chaque machine, qui n'est pas versionné. Après un clone, créez-le une fois, à la racine du dépôt, avant de lancer `/speckit-plan` :

```sh
echo '{"feature_directory":"specs/001-suivi-temps-de-jeu"}' > .specify/feature.json
```

Les scripts de spec-kit installés ici sont en shell : sous Windows, il faut Git Bash ou WSL.

## Licence

[MIT](LICENSE). Les polices embarquées dans `crates/ui/assets/fonts/` restent sous SIL OFL 1.1 ; leurs licences sont dans les fichiers `OFL-*.txt` du même dossier.
