# Passages performance

Chaque chantier de performance porte sur un seul secteur et se documente dans `docs/perf/<secteur>.md`, référencé ci-dessous.

Méthode : mesurer d'abord avec un banc reproductible versionné dans le dépôt (plusieurs exécutions, médiane et dispersion : CPU, mémoire, disque, réveils) ; trouver ce qui limite avant de toucher au code ; ne changer le code que pour un gain d'au moins 20 % hors du bruit ; garder les mêmes sorties avant et après, avec un garde-fou par comptage (allocations, requêtes, écritures) plutôt qu'un chronomètre en CI.

Budget de référence : le suivi en arrière-plan, fenêtre fermée, consomme en moyenne moins de 1 % d'un cœur et moins de 50 Mo de mémoire résidente sur une heure de jeu (SC-006).

| Secteur | Document | Résultat |
| --- | --- | --- |
| Boucle de suivi en arrière-plan (Linux) | [boucle-de-suivi.md](boucle-de-suivi.md) | CPU divisé par 6 (0,13 % → 0,021 % d'un cœur avec un jeu ouvert), lectures du système divisées par plus de 1 000 ; réveils ramenés de 132 à 12 par minute après une régression de `blocking` 1.7.0 (#54) |
| Écritures disque du suivi pendant une partie | [ecritures-du-suivi.md](ecritures-du-suivi.md) | Une trame de journal par minute de jeu au lieu de deux : 1 200 Kio écrits par heure au lieu de 1 680, appels d'écriture divisés par 2 ; plancher fixé par FR-007 ; puis chaque commit forcé sur le disque pour tenir FR-007 en cas de coupure de courant (#77) : 1 680 Kio par heure, un `fsync` par minute de jeu |
