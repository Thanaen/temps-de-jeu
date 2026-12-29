# Contrat : le relevé des amis

L'agent lance son propre exécutable avec `--steam-friends`. Ce processus fait un relevé, écrit une ligne de JSON sur sa sortie standard et finit.

```json
{"app": 900001, "placed": true,
 "friends": [{"external_id": "7656…", "name": "Ada", "tie": "together"}]}
```

- `null` : Steam fermé, déconnecté ou d'une version inconnue, ou aucun jeu Steam en cours.
- `tie` : `together` ou `possible`. Un ami sur un autre serveur sans salon commun, ou sur un autre jeu, n'est pas dans la liste.
- `placed` : Steam dit où est l'utilisateur.

| Règle | Valeur |
| --- | --- |
| Cadence | 60 s entre deux demandes, seulement si la session d'un jeu Steam est ouverte. Un jeu est de Steam par ses sources en base, pas par son processus : Windows ne dit pas d'où il vient |
| Durée | arrêté par l'agent au bout de 10 s, et de lui-même si l'agent n'est plus là |
| Échec | code de sortie non nul ou sortie illisible : pas de relevé, le suivi continue |
| Journal | jamais un nom ni un identifiant |
| Hors de l'essai | l'argument n'est pas reconnu |
