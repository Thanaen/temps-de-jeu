# Temps de Jeu : direction artistique et design system « Cadran »

État au 6 décembre 2026, après cinq tours de relecture.

- Maquettes : canvas « Temps de Jeu : directions artistiques et design system » (hors dépôt, régénérable depuis `maquettes/`). Les planches « Design system Cadran » y font foi pour le dessin ; ce document en donne les règles par écrit.
- Valeurs : `tokens.json` (toutes plateformes) et `theme.rs` (esquisse Rust, non compilée), générés depuis les mêmes sources que les maquettes.
- Règles apprises pendant la relecture : [`DESIGN.md`](../../DESIGN.md), à la racine du dépôt.
- Sources des maquettes : [`maquettes/`](maquettes/README.md) (générateur Node ; `node export-tokens.mjs <dossier>` régénère les tokens).
- Spec et constitution : fichiers spec-kit du projet (constitution, spec `001-suivi-temps-de-jeu`).

## 1. Direction

« Cadran » traite l'app comme un instrument de mesure : il affiche, il ne commente pas.

- Sombre par défaut, thème clair fourni, mêmes noms de tokens dans les deux.
- Deux fontes embarquées (licence OFL) : Instrument Sans pour les textes, Azeret Mono pour les chiffres d'une durée, dont la chasse fixe garde les compteurs immobiles.
- Un seul accent, orange, réservé au présent : jeu en cours, aujourd'hui, semaine ou mois en cours. Les contrôles activés (bascule, segment actif, jour affiché) n'utilisent pas l'accent. Les écarts entre périodes s'écrivent en mots, jamais en vert ou en rouge.
- Tout est plat. Le relief (ombre portée) est réservé à ce qui flotte : menus, infobulles, message d'annulation, popover de la zone de notification.
- Presque rien n'est animé (section 6).

Écartées par le développeur le 5 décembre 2026 : B « Relevé » (éditorial clair) et C « Jaquette » (couleur tirée des jaquettes). Elles restent visibles sur la première rangée du canvas.

## 2. Tokens

Valeurs exactes dans `tokens.json`.

### Couleurs

| Token | Sombre | Clair | Usage |
| --- | --- | --- | --- |
| `bg_app` | #0D0F11 | #F5F6F7 | Fond de la fenêtre |
| `bg_surface` | #14171A | #FFFFFF | Bandeau « En cours », bloc « Tout est prêt » |
| `bg_raised` | #1B1F23 | #FFFFFF | Boutons, menus, popover |
| `bg_hover` | #20252A | #ECEEF0 | Survol |
| `border_subtle` | #23282E | #E1E4E8 | Séparateurs, contour d'un jour à 0 min |
| `border_strong` | #39414A | #C3C9D0 | Contour des contrôles, axe des graphiques, bouton enfoncé |
| `text_primary` | #F3F5F6 | #101316 | Chiffres, noms, bascule activée, jour affiché |
| `text_secondary` | #A9B1B9 | #4A535D | Libellés, légendes |
| `text_tertiary` | #868F99 | #626B75 | En-têtes de colonnes, jours |
| `accent` | #FF7A1A | #C74A07 | Le présent : point « En cours », barre et trait d'aujourd'hui |
| `accent_text` | #FF8A33 | #B4430A | Texte « En cours » |
| `on_accent` | #140A02 | #FFFFFF | Texte posé sur l'accent |
| `data_bar` | #66717D | #7F8892 | Barres des périodes passées, barres de part, pouce de défilement |
| `data_bar_muted` | #3A424A | #C3C9D0 | Jour à 0 min dans un graphique |
| `data_track` | #23282E | #E1E4E8 | Piste des barres de part |
| `heat_0` à `heat_4` | voir tokens | voir tokens | Calendrier ; `heat_0` est la couleur du fond (case creuse) |
| `danger` | #FF7B6E | #C6281C | Suppression d'une session, rien d'autre |
| `focus_ring` | #F3F5F6 | #101316 | Anneau de focus clavier |

Contrastes contrôlés à chaque génération (WCAG AA) : texte 4,5:1 au moins sur les quatre fonds, éléments graphiques 3:1. Dernier contrôle : 0 défaut.

### Typographie

| Token | Corps | Usage |
| --- | --- | --- |
| `hero` | 88, Azeret Mono 400 | Le temps du jour |
| `display` | 40, Azeret Mono 400 | Total d'une période ou d'un jeu |
| `h1` | 24 / 1,2, Instrument Sans 600 | Nom du jeu sur sa fiche |
| `title` | 20 / 1,2, 600 | Titre d'écran |
| `lead` | 16, 500 | Lignes de liste et leur durée |
| `body` | 14 / 1,35, 400 ou 500 | Libellés, onglets, texte courant |
| `small` | 13, 400 ou 500 | Légendes, boutons |
| `caption` | 12 | Plus petit corps autorisé |

Une durée : heures et minutes, jamais de secondes ; chiffres en Azeret Mono, unité en Instrument Sans 500 dans la couleur secondaire. À partir de 32 px, l'unité passe à 42 % du corps, sans descendre sous 13 px.

### Mesures

Base 4 px (4, 8, 12, 16, 20, 24, 32, 40, 48, 64). Rayons : 2 (barres), 4 (jaquettes), 6 (boutons, cases), 10 (menus, popover, bloc du premier lancement). Marges de page 32, gouttière 48, contenu limité à 1 200 px et centré. Fenêtre minimale 820 × 660 ; sous 740 px de haut, l'accueil montre 4 jeux au lieu de 5. Cibles cliquables de 32 px de haut au minimum. Barre d'onglets 52 px, bandeau « En cours » 60 px.

## 3. Écrans

Trois onglets, Accueil, Historique et Jeux, plus Réglages en icône. La barre d'onglets et le bandeau « En cours » sont toujours là.

| Écran | Ce qu'il montre | Exigences couvertes |
| --- | --- | --- |
| Accueil | Temps du jour, graphique de la semaine, temps de la semaine avec l'écart en mots, jeux les plus joués (5, puis « et N autres jeux cette semaine » qui déplie sur place) | FR-010, SC-005 |
| Accueil sans session | Même structure à zéro et bloc « Tout est prêt » à la place de la liste | Zéro configuration |
| Historique | Semaine (7 barres), Mois (calendrier à teintes), Année (12 barres) ; le jour choisi et ses sessions à droite | FR-012 |
| Jeux | Liste triable par temps de jeu ou dernière session ; temps importé écrit à part (« 118 h avant le suivi ») | FR-013 |
| Fiche d'un jeu | Temps de jeu, sessions, session moyenne, jeu ouvert, temps d'avant le suivi, graphique par semaine, sessions | FR-013 |
| Programmes non reconnus | Une ligne par programme, « C'est un jeu » ou « Ce n'est pas un jeu », sans confirmation | SC-007, FR-020 à 023 |
| Programmes écartés | Liste des noms, « Proposer de nouveau » | FR-023 |
| Réglages | Thème, langue, démarrage, accès à Internet, export CSV et JSON, programmes écartés | FR-031 |
| Zone de notification | Jeu en cours et sa durée, temps du jour, Ouvrir, Quitter et arrêter le suivi | |

## 4. Composants et états

Dessinés sur la planche « Composants » du canvas.

- **Boutons** (hauteur 32) : secondaire par défaut, ghost, danger ; le bouton plein en accent reste en réserve. États : repos, survol (`bg_hover`), enfoncé (`border_strong`), focus, désactivé (opacité 0,45).
- **Focus clavier** : deux ombres étalées, 2 px de la couleur du fond puis 2 px de `focus_ring`. Onglet : anneau de 2 px autour du libellé, dans une boîte de 32 px. Segment : anneau de 2 px collé au segment.
- **Onglets** : l'actif se distingue par la couleur et un trait de 2 px, sans changer de graisse.
- **Sélecteur segmenté** : segment actif en fond `border_strong` et contour `data_bar`. Sert aussi à la langue.
- **Bascule** : 40 × 24 dans une cible de 44 × 32 ; activée, piste claire et pastille sombre.
- **Ligne de jeu** : clic pour ouvrir la fiche ; clic droit, ou « … » au survol et au focus à une place réservée, pour le menu Corriger. Le fond du survol déborde de 12 px de chaque côté, le contenu ne bouge pas.
- **Barres** : valeur écrite au-dessus de chaque barre, hauteur fixe de 140 px, échelle donnée par la plus haute barre avec un plancher d'une heure. Colonnes réparties sur toute la largeur, barre plafonnée à 64 px (72 dans l'historique et la fiche). Emplacements vides gardés : 7 jours, 8 semaines remplies par la droite, 12 mois. Douze mois, ou semaines dès 100 h : heures arrondies sans unité sous « …, en heures », valeur exacte en infobulle.
- **Calendrier** : jour à 0 min en case creuse, quatre teintes relatives à la plus grosse journée du mois (échelle d'au moins 2 h), jour à venir ou d'avant le suivi réduit à son numéro. Jour affiché : 2 px de `text_primary`, 1 px de fond, puis la teinte. Aujourd'hui : numéro gras et trait d'accent sous la case. Au clavier, la sélection suit le focus.
- **Flèches de période** : désactivées quand il n'y a rien avant le début du suivi ou après la période en cours.
- **Message d'annulation** : pas de fenêtre de confirmation ; l'action s'applique et un message, en bas à gauche du contenu, propose de l'annuler pendant 8 secondes (480 px au plus, deux lignes au plus). Ctrl+Z ou Cmd+Z fait de même. Plusieurs actions dans le délai : un seul message qui les compte, et le bouton devient « Tout annuler ».
- **Défilement** : onglets et bandeau fixes, le reste défile d'un bloc ; sur Jeux et Programmes écartés, le bloc d'en-tête reste fixe et seules les lignes défilent. Barre dessinée par l'app : pouce de 8 px, `data_bar`, `text_secondary` au survol.
- **Infobulle** : apparaît d'un coup après 400 ms, sans délai d'un élément à son voisin ; ne répète jamais un texte visible.
- **Bloc « Tout est prêt »** : tant qu'aucune session n'est mesurée. Si un programme non reconnu attend, sa deuxième ligne devient un lien vers l'écran des programmes.
- **Zone de notification** : popover sur Windows et macOS, menu natif là où le bureau n'accepte que cela. Le menu natif est aussi le repli accepté partout si le popover coûte trop cher.

## 5. Écriture

- Durées : « 2 h 05 », « 41 min », « moins de 1 min », « 0 min » pour zéro. Heure d'horloge au format du système : « 20:12 ».
- Tournures impersonnelles, ni tu ni vous. Aucun jugement, aucun objectif.
- Écarts : « 2 h 25 de plus que la semaine dernière à ce stade », « Autant que… » sous une minute d'écart, rien si la période précédente n'existe pas.
- Termes fixés : « Programmes non reconnus », « Programmes écartés », « Proposer de nouveau », « Jeu ouvert » (temps pendant lequel le jeu est resté ouvert), « Avant le suivi », « Suivi actif ».
- Un nom de jeu tient sur une ligne et se coupe par la fin ; un nom de programme se coupe au milieu ; une durée ne se coupe jamais et ne rétrécit jamais.
- Accords : « 0 jeu », « 1 jeu », « 2 jeux ». Chaque liste vide dit en une phrase ce qui la remplira.
- Typographie française : espaces insécables dans les durées, les milliers, avant « : ; ? ! » et dans les guillemets.

## 6. Mouvement

Tout ce qui se voit plusieurs fois par jour s'affiche d'un coup. Cinq animations seulement, détaillées dans `tokens.json` (`motion_recipes`) et sur la planche « Mouvement » :

| Élément | But | Résumé | Mouvement réduit |
| --- | --- | --- | --- |
| Ligne retirée d'une liste | Montrer quelle ligne part | Contenu effacé en 120 ms, place refermée en 200 ms, clics ignorés 200 ms | Retrait instantané |
| Message d'annulation | Faire remarquer l'offre | Fondu et montée de 8 px en 200 ms, sortie en 120 ms | Fondu seul |
| Jaquette téléchargée | Éviter un flash | Fondu de 200 ms par-dessus les initiales, une seule fois | Le fondu reste |
| Bascule | Montrer le changement d'état | Seule la pastille glisse, 120 ms ; les couleurs changent d'un coup | Instantané |
| Point « En cours » | Signaler qu'une mesure démarre | Trois battements d'opacité sur 6 s, puis fixe | Point fixe |

Tokens : 120 ms et 200 ms ; `ease_out` = 1 − (1 − t)^5, `ease_out_soft` = 1 − (1 − t)^3, `ease_in_out` en quart. Les formules font foi, les courbes de Bézier des maquettes n'en sont que des approximations.

Onze candidats rejetés, avec leur raison, sur la même planche : ouverture de la fenêtre, changement d'onglet, croissance des barres, compteurs, survols, menus, sélection d'un jour, premier lancement, flèches de période, bandeau, dépliage d'une liste.

## 7. Réalisation en GPUI

Rien dans les maquettes ne demande ce que GPUI n'a pas : ni espacement des lettres, ni flou, ni ombre interne, ni dégradé radial, ni transformation d'un conteneur, ni outline.

À la charge de l'app, et dessiné en conséquence :

- **Lignes de base.** GPUI aligne les bas des boîtes de texte. Même interligne pour tous les textes d'une rangée ; quand deux corps se suivent, marge basse sur le plus petit, calculée avec les métriques des fontes (`font_metrics` dans les tokens). Avec un interligne de 1 : 8 px pour l'unité du hero, 3 px pour celle du display, 2 px entre une valeur de 24 et une de 40.
- **Barre de défilement** : GPUI fait défiler mais ne dessine pas de barre.
- **Interruption d'une animation** : elle s'écrit à la main, la valeur courante devient le nouveau départ.
- **Déplacements** : marge animée pour la montée du message, position animée pour la pastille, hauteur animée et contenu rogné pour le repli d'une ligne.
- **Icône de zone de notification** : hors GPUI.

À vérifier au plan technique : chiffres tabulaires (`tnum`) d'Instrument Sans, sinon ces chiffres passent en Azeret Mono ; source du réglage « réduire les animations » sur chaque système ; premier plan sous Wayland, dont dépend l'état « Mesure moins fine sur ce système » ; fonte de repli pour les écritures non latines.

## 8. Données extrêmes

Les écrans ont été rendus avec quatre jeux de données en plus de la démonstration, à 820, 1120 et 1600 px : pire cas (noms très longs, 20 000 h, 240 jeux, 137 programmes écartés, journée de 14 h, session de moins d'une minute), tout à exactement 1, lundi matin (rien joué, jeu importé jamais relancé), premier lancement. Les règles qui en sortent sont dans `DESIGN.md`.

## 9. Questions de produit ouvertes

Le dessin a pris une option par défaut pour chacune ; aucune n'est tranchée.

1. Sur quoi porte « à ce stade » dans les comparaisons de la période en cours (même jour de la semaine, même heure).
2. Sessions d'un jeu écarté : effacées (texte actuel « Sessions effacées », FR-020) ou seulement sorties des statistiques.
3. Garder le nom des programmes écartés, alors que le principe III dit de ne rien garder à leur sujet.
4. « Jeux » ou « Bibliothèque » pour l'onglet (FR-013 dit bibliothèque).
5. « Jeu ouvert » remplace « temps lancé » de la spec ; « au démarrage de l'ordinateur » remplace « ouverture de session » (FR-001).
6. Un seul interrupteur Internet pour les jaquettes et la vérification de mise à jour.
7. Sessions de moins d'une minute : enregistrées ou non.
8. Jour auquel compte une session qui passe minuit (les maquettes la comptent le jour où elle commence).
9. Recherche dans Jeux pour les grandes bibliothèques ; « tout écarter » quand beaucoup de programmes attendent.
10. Popover ou menu natif dans la zone de notification.
11. Le format des durées diffère de celui d'autres apps du même développeur : voulu ou à aligner.
