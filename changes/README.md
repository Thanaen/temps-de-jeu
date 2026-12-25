# Notes de version

Toute PR `feat`, `fix` ou `perf` qui change l'application ajoute ici un fichier `changes/<sujet>.md`. La CI le vérifie.

Le fichier tient en deux lignes, une par langue, qui disent simplement ce qui change pour l'utilisateur :

```
fr: L'accueil affiche le jeu en cours et la durée de la session.
en: The home screen shows the game in progress and how long the session has lasted.
```

- Une phrase par langue, du point de vue de l'utilisateur, sans jargon technique ni numéro d'exigence.
- Le nom du fichier reprend le sujet de la PR, en minuscules avec des tirets : `accueil-jeu-en-cours.md`.
- À chaque version, `scripts/release-notes.sh` rassemble les fichiers ajoutés depuis la précédente. Ils restent ensuite ici : modifier une note déjà publiée n'annonce rien, il en faut une nouvelle.
