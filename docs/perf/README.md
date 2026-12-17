# Passages performance

Chaque chantier de performance porte sur un seul secteur et se documente dans `docs/perf/<secteur>.md`, référencé ci-dessous.

Méthode : mesurer d'abord avec un banc reproductible versionné dans le dépôt (plusieurs exécutions, médiane et dispersion : CPU, mémoire, disque, réveils) ; trouver ce qui limite avant de toucher au code ; ne changer le code que pour un gain d'au moins 20 % hors du bruit ; garder les mêmes sorties avant et après, avec un garde-fou par comptage (allocations, requêtes, écritures) plutôt qu'un chronomètre en CI.

Budget de référence : le suivi en arrière-plan, fenêtre fermée, consomme en moyenne moins de 1 % d'un cœur et moins de 50 Mo de mémoire résidente sur une heure de jeu (SC-006).

| Secteur | Document | Résultat |
| --- | --- | --- |
| Boucle de suivi en arrière-plan (Linux) | [boucle-de-suivi.md](boucle-de-suivi.md) | CPU divisé par 6 (0,13 % → 0,021 % d'un cœur avec un jeu ouvert), lectures du système divisées par plus de 1 000 ; réveils ramenés de 132 à 12 par minute après une régression de `blocking` 1.7.0 (#54) |
| Écritures disque du suivi pendant une partie | [ecritures-du-suivi.md](ecritures-du-suivi.md) | Une trame de journal par minute de jeu au lieu de deux, appels d'écriture divisés par 2 ; puis un `fsync` par commit pour tenir FR-007 en cas de coupure de courant (#77) : 1 680 Kio écrits par heure de jeu, comme avant #76 |
| Agrégats des statistiques | [agregats.md](agregats.md) | Accueil 26 fois plus rapide sur 5 ans d'historique, 70 fois sur 10 ans (4,4 ms → 0,17 ms ; 16 ms → 0,22 ms) : il ne lit plus tout l'historique ; fiche d'un jeu 8 fois plus rapide ; liste Jeux inchangée (essai écarté) |
| Classement des programmes | [classement.md](classement.md) | Le sondage qui suit la relecture des catalogues (toutes les 15 minutes) passe de 84 ms à 4,3 ms : les fichiers voisins des programmes sans indice ne sont plus relus |
| Jaquettes | [jaquettes.md](jaquettes.md) | Jaquettes enregistrées à leur taille d'affichage : l'interface décode dix fois moins d'octets (16 jaquettes : 142 → 11 Mo de mémoire résidente sous rendu logiciel), le disque est divisé par 6 ; celles déjà enregistrées sont réduites au démarrage |
| Ouverture de l'app jusqu'à l'accueil (SC-005) | [ouverture.md](ouverture.md) | Accueil complet à la première image peinte, en 0,45 à 0,48 s (médianes) pour un budget de 3 s, sous Xvfb en rendu logiciel ; ni la taille de la base ni le lancement de l'agent n'y changent grand-chose ; le temps est dans le démarrage de GPUI et le premier rendu, aucun changement de code |
| Sobriété de l'agent sur une heure (SC-006) | [sobriete.md](sobriete.md) | Budget tenu sous Linux : 0,022 % d'un cœur et 16,6 Mo avec un jeu ouvert (budget 1 % et 50 Mo) ; une heure simulée compte 720 sondages, 60 écritures et 4 relectures des catalogues avec un jeu, aucune écriture au repos, gardés en CI ; aucun changement de code |
| Mémoire résidente du suivi, fenêtre fermée (SC-006) | [memoire-agent.md](memoire-agent.md) | 17 à 20 Mo selon les séries avec un jeu ouvert (le maximum varie de 2 Mo) ; compilé seul, sans l'interface, l'agent tiendrait en 12 à 14 Mo (−28 %) : l'écart est surtout fait de pages de données de l'exécutable complet (3 Mo), puis de code (1,5 Mo). Aucun changement de code (choix R2, budget tenu) ; `bench-agent.sh` donne la répartition |
| Interface ouverte au repos | [interface-ouverte.md](interface-ouverte.md) | Avec un jeu en cours, la fenêtre ouverte se redessine quand une durée affichée change, une ou deux fois par minute, au lieu de chaque seconde : 2,10 % → 0,79 % d'un cœur sous Xvfb en rendu logiciel, Xvfb divisé par 8 ; au repos, inchangé (0,65 %) : le reste est la boucle de rafraîchissement de GPUI sous X11, 60 tours par seconde fenêtre visible |
