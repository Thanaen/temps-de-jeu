# DESIGN.md : règles apprises en dessinant « Cadran »

Ce fichier rassemble ce que cinq tours de relecture, puis quatre tours sur les ajouts du 6 décembre 2026, ont appris, sous forme de règles à appliquer à tout nouvel écran de Temps de Jeu. Chaque règle vient d'un défaut réellement trouvé. Le système lui-même est décrit dans [`docs/design/design-system.md`](docs/design/design-system.md).

## Rien ne saute

1. Une place qui peut être vide est réservée : la ligne de comparaison sous un total, les trois lignes sous le temps du jour, la place du bouton « … » dans une ligne. Le contenu arrive, la mise en page ne bouge pas.
2. Un graphique a une hauteur fixe et garde ses emplacements vides (7 jours, 8 semaines, 12 mois). Son échelle a un plancher d'une heure : une minute isolée ne remplit pas le graphique.
3. Une fenêtre glissante se remplit par la droite : la période en cours reste au même endroit d'une semaine à l'autre.
4. Un contrôle qui change de libellé ne déplace pas ses voisins : flèches de période avant le titre, crayon et « … » à place fixe à côté d'un titre qui peut passer sur deux lignes.
5. L'état vide d'un écran est le même écran à zéro, pas un autre écran. Le premier lancement montre la vraie structure, vide.
6. Une ligne qui peut être retirée avec une animation a une hauteur fixe, écrite dans les tokens.

## L'accent et les signes

7. L'orange dit « maintenant », jamais « activé » ni « sélectionné ». Un contrôle activé est clair, pas orange. Seule exception : le logo, dont l'aiguille est orange en permanence (choix du mainteneur, #112).
8. Un état se lit à la forme avant la couleur : jour à 0 min en case creuse, jour affiché cerclé, segment actif avec fond et contour.
9. Le même état porte le même signe partout : le jour affiché est cerclé de la même façon sur une barre et dans le calendrier.
10. L'anneau extérieur n'appartient qu'au focus clavier. Dans un groupe où l'on choisit un élément, la sélection suit le focus, pour ne jamais voir deux éléments cerclés.
11. Un anneau de focus tient dans son conteneur : celui d'un onglet entoure le libellé, pas toute la hauteur de la barre.

## Nombres et noms

12. Une durée ne se coupe jamais, ne rétrécit jamais et ne s'arrondit pas. Deux exceptions, au-dessus des barres d'un graphique seulement : les heures arrondies (douze mois, et semaines ou jours dès 100 h) et « < 1 min » au-dessus d'une barre de la semaine, faute de place. L'infobulle garde la durée entière (« moins de 1 min »).
13. C'est le nom qui cède : un nom de jeu se coupe par la fin, un nom de programme au milieu pour garder ce qui distingue deux exécutables. Le nom complet est en infobulle quand il est coupé.
14. Rien n'est écrit pour une période d'avant le début du suivi : ni « 0 min », ni barre. Zéro veut dire « mesuré, et rien joué ».
15. Les chiffres qui se comparent en colonne sont à chasse fixe.
16. Les totaux se recoupent : la somme d'une liste égale le total affiché au-dessus, sur tous les jeux de données de test. Les relecteurs ont trouvé chaque écart.

## Écrire

17. Un message d'annulation dit tout ce que son bouton défait. Plusieurs actions : un compte, et « Tout annuler ».
18. Une phrase d'aide doit rester vraie dans le pire cas. « Il est reconnu tout seul » était fausse pour un jeu non reconnu ; elle a été remplacée.
19. Un mot n'a qu'un sens : « session » désigne une partie jouée, donc pas « ouverture de session ». Une action n'a qu'un nom, du bouton au message.
20. Une infobulle ne répète jamais un texte visible.
21. Le libellé lu par un lecteur d'écran nomme l'objet : « Corriger Astérie », « vendredi 4 décembre : 4 heures 40 minutes (aujourd'hui) ».
22. Les espaces insécables s'écrivent dans les textes français (`pkg/ui/logic/text_*.blood`). Ne pas porter dans l'app les expressions régulières du générateur de maquettes : elles s'appliquent aussi aux noms de jeux et de programmes, qui sont des données et doivent rester tels quels, et elles n'ont pas de sens en anglais.

## Mouvement

23. Avant d'animer : à quelle fréquence est-ce vu, et quel est le but, en un mot. Plusieurs fois par jour : pas d'animation.
24. Une animation qui peut être relancée repart de sa valeur courante. Les ressorts de Blood UI le font ; une animation calculée par l'app doit le faire aussi.
25. Ne pas interpoler deux couleurs qui se croisent : la pastille de la bascule disparaissait à mi-course. Seule sa position est animée.
26. Quand une ligne part, la suivante arrive sous le curseur avec les mêmes boutons : le second clic d'un double clic (moins de 400 ms, au même endroit) est ignoré. Le clavier et les autres lignes répondent toujours : trier vite ne perd aucune décision.
27. Une image clé se vérifie : chaque image intermédiaire doit se trouver entre son départ et son arrivée. Une démonstration ne joue rien au chargement.
28. Mouvement réduit veut dire moins et plus doux, pas zéro. Plus aucun déplacement ni repli : la ligne retirée part d'un coup. Une pulsation répétée s'arrête : le point reste fixe. Seul reste le fondu d'une chose qui arrive : message d'annulation, jaquette.

## Blood UI

29. Des textes de corps différents s'alignent par leur ligne de base (`.Baseline`), pas par le bas de leur boîte.
30. Ce que Blood UI ne fournit pas se dessine : barre de défilement, logo. L'anneau de focus vient du moteur : lui désigner la forme à entourer (`focus_for`).
31. Un en-tête collé pendant le défilement n'existe pas : le bloc d'en-tête reste fixe et seule la liste défile.

## Tester avec le pire

32. Chaque écran se regarde avec cinq jeux de données (démonstration, pire cas, tout à 1, lundi matin, premier lancement) et à 820, 1120 et 1600 px.
33. Les captures d'un tour de relecture viennent d'un dossier neuf. Une vieille image relue a coûté un faux constat.

## Confirmer, effacer, promettre

34. Une fenêtre de confirmation seulement pour ce qui ne se défait pas. Tout ce qui se défait passe par le message d'annulation : une fenêtre dessinée pour une suppression annulable a été retirée.
35. Avant d'écrire un texte qui promet (« Les réglages sont conservés », « une seule fois par jeu »), relire l'exigence. La spec avait changé entre deux tours, et deux promesses allaient plus loin qu'elle.
36. Deux planches qui se suivent montrent le même cas. L'écran « juste après » montrait un bandeau au repos alors qu'un jeu tournait sur l'écran « juste avant ».
37. « Effacer » est réservé aux données ; un champ se « vide ». Deux entrées voisines qui effacent toutes deux disent chacune ce qu'elles effacent.
38. Un état désactivé reste lisible : un bouton danger désactivé prend la couleur du bouton secondaire désactivé, une bascule inactive garde son contour.
39. Dès qu'un réglage a une description, son contrôle s'aligne sur la ligne du titre. Centré sur sept lignes, il flottait loin de ce qu'il règle.

## Couleurs des jeux

40. La couleur d'un jeu vient de sa jaquette, ramenée à la clarté et à la chroma du thème : chaque jeu pèse autant, quel que soit son temps, sauf l'écart de clarté qui sépare deux jeux trop proches. L'orange n'est jamais celle d'un jeu, le gris est celle des jeux hors de la liste. L'écart entre deux jeux se mesure sur la couleur que l'écran montre, pas sur celle qu'on a demandée. Et il se mesure aussi pour un deutéranope : un bleu-vert et un rose, très différents pour la plupart, se confondaient.
41. Une infobulle ne cache jamais une valeur : celle d'une barre passe sous la colonne, pas sur la barre voisine.
