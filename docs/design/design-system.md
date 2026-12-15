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
- Tout est plat. Le relief (ombre portée) est réservé à ce qui flotte : menus, infobulles, message d'annulation, fenêtre de confirmation, popover de la zone de notification.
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
| `accent_hover` | #FF8F3D | #B04105 | Survol du bouton plein en accent, gardé en réserve |
| `accent_text` | #FF8A33 | #B4430A | Texte « En cours » |
| `on_accent` | #140A02 | #FFFFFF | Texte posé sur l'accent |
| `data_bar` | #66717D | #7F8892 | Barres des périodes passées, barres de part, pouce de défilement |
| `data_bar_muted` | #3A424A | #C3C9D0 | Jour à 0 min dans un graphique |
| `data_track` | #23282E | #E1E4E8 | Piste des barres de part |
| `heat_0` à `heat_4` | voir tokens | voir tokens | Calendrier ; `heat_0` est la couleur du fond (case creuse) |
| `danger` | #FF7B6E | #C6281C | Suppression seulement : une session, un jeu, toutes les données |
| `focus_ring` | #F3F5F6 | #101316 | Anneau de focus clavier |
| `shadow` | #00000073 | #10131624 | Ombre portée de ce qui flotte : menus, popover, fenêtre de confirmation, infobulle, message d'annulation |
| `veil` | #00000099 | #10131666 | Voile sous la fenêtre de confirmation : le reste de l'app, sans flou |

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

Trois onglets, Accueil, Historique et Jeux, plus Réglages en icône. La barre d'onglets et le bandeau « En cours » sont toujours là. « Version X disponible » (provisoire : la maquette le place dans le pied des Réglages) se montre à droite de la barre d'onglets, en `text_secondary`, graisse 400, sans allure de lien.

| Écran | Ce qu'il montre | Exigences couvertes |
| --- | --- | --- |
| Accueil | Temps du jour, graphique de la semaine, temps de la semaine avec l'écart en mots, jeux les plus joués (5, puis « et N autres jeux cette semaine » qui déplie sur place) | FR-010, SC-005 |
| Accueil sans session | Même structure à zéro et bloc « Tout est prêt » à la place de la liste | Zéro configuration |
| Historique | Semaine (7 barres), Mois (calendrier à teintes), Année (12 barres) ; le jour choisi et ses sessions à droite | FR-012 |
| Jeux | Liste triable par temps de jeu ou dernière session, avec un champ de recherche ; temps importé écrit à part (« 118 h avant le suivi ») | FR-013 |
| Fiche d'un jeu | Temps de jeu, sessions, session moyenne, jeu ouvert, temps d'avant le suivi (une valeur par launcher, dans l'ordre de la ligne sous le nom), graphique par semaine (huit dernières semaines) ou par jour (la semaine en cours, « Temps de jeu par jour cette semaine »), sessions : cinq lignes, puis par pages de 50 (« Les 31 sessions » quand la suite tient en une page, sinon « 50 sessions de plus »), puis « Réduire la liste » ; « – en cours » seulement pour la session que l'agent mesure ; place du « … » de chaque session réservée ; menu Corriger : renommer, fusionner, séparer un jeu fusionné, « Ce n'est pas un jeu », « Supprimer le jeu » | FR-013, FR-020, FR-022, FR-023, FR-025, FR-026 |
| Programmes non reconnus | Une ligne par programme, « C'est un jeu » ou « Ce n'est pas un jeu », sans confirmation | SC-007, FR-021 |
| Programmes écartés | Liste des noms, « Proposer de nouveau » | FR-024 |
| Réglages | Thème, langue, démarrage, accès à Internet (avec ce que voient les services interrogés), export CSV et JSON, programmes écartés, « Effacer toutes les données » | FR-016, FR-026, FR-031, FR-034, FR-036 |
| Zone de notification | Jeu en cours et sa durée, temps du jour, Ouvrir, Quitter et arrêter le suivi | |

## 4. Composants et états

Dessinés sur la planche « Composants » du canvas.

- **Boutons** (hauteur 32) : secondaire par défaut, ghost, danger ; le bouton plein en accent reste en réserve. États : repos, survol (`bg_hover`), enfoncé (`border_strong`), focus, désactivé (opacité 0,45).
- **Focus clavier** : deux ombres étalées, 2 px de la couleur du fond puis 2 px de `focus_ring`. Onglet : anneau de 2 px autour du libellé, dans une boîte de 32 px. Segment : anneau de 2 px collé au segment.
- **Onglets** : l'actif se distingue par la couleur et un trait de 2 px, sans changer de graisse.
- **Sélecteur segmenté** : segment actif en fond `border_strong` et contour `data_bar` ; segment inactif opaque, en `bg_raised`, `bg_hover` au survol ; 2 px entre deux segments, pour que l'anneau de focus ne soit jamais recouvert. Un seul arrêt de tabulation, sur le segment actif ; les flèches gauche et droite choisissent le voisin et lui passent le focus (la sélection suit le focus). Sert aussi à la langue.
- **Liste de Jeux** : tri par temps de jeu par défaut, ou par dernière session (jeux jamais lancés à la fin) ; à égalité, par nom, sans tenir compte des majuscules, des accents ni des ligatures. Le tri n'apparaît que dès deux jeux. Dernière session : « aujourd'hui », « hier », le jour de la semaine dans les six derniers jours, puis « 24 oct. », et « 24 oct. 2025 » pour une autre année ; « aucune » si le jeu n'a jamais été lancé depuis le début du suivi. Temps d'avant le suivi sous le nom, en heures entières arrondies (« 118 h avant le suivi »), en minutes sous une heure (« 42 min avant le suivi »). Un filet sous les en-têtes de colonnes et sous chaque ligne.
- **Bascule** : 40 × 24 dans une cible de 44 × 32 ; activée, piste claire et pastille sombre. Inactive : à l'arrêt, piste vide, contour gardé, pastille en `text_primary` à 45 %, comme le texte d'un bouton désactivé ; elle reste atteignable au clavier pour que sa description soit lue, mais ne change pas d'état ; un seul cas, le lancement au démarrage coupé depuis les réglages du système (FR-016). La description d'un réglage est lue comme la description de son contrôle.
- **Réglages** : une description tient en paragraphes de 560 px de large au plus, séparés de 8 px ; dès qu'un réglage a une description, son contrôle s'aligne sur la ligne du titre. « CSV » et « JSON » sont désactivés tant qu'il n'y a aucun jeu (« Rien à exporter pour l'instant. ») ; « Tout effacer… » l'est tant qu'il n'y a rien à effacer (« Rien à effacer pour l'instant. »). « CSV » et « JSON » ouvrent le sélecteur de dossier du système (validation « Exporter ici ») : le CSV fait deux fichiers, et un même geste vaut pour les deux formats. Le bouton cliqué reste enfoncé tant que le sélecteur est ouvert ; un second clic ne fait rien. Un fichier déjà présent n'est jamais remplacé : l'export prend « (2) », « (3) »…, les deux CSV ensemble. Un message sans bouton dit le résultat : « Historique exporté dans Documents : temps-de-jeu.json. », « Historique exporté dans Documents : 2 fichiers CSV. » (le nom du dossier, coupé par la fin au-delà de 32 signes) ; « L'historique n'a pas pu être écrit dans Documents : rien n'a été exporté. » ; « L'historique n'a pas pu être lu : rien n'a été exporté. ». Sous Linux sans sélecteur (pas de portail), l'export va dans le dossier des téléchargements, sinon le dossier personnel, et le message de réussite le nomme ; ailleurs, ou sans aucun des deux dossiers : « La fenêtre de choix du dossier n'a pas pu s'ouvrir : rien n'a été exporté. ». Tout effacé pendant que le sélecteur était ouvert : rien n'est écrit, « Rien à exporter pour l'instant. ». Fermé sans choix, le sélecteur ne laisse rien. Désactivé, un bouton danger prend la couleur de texte du bouton secondaire désactivé. Lancement au démarrage coupé depuis le système : l'app ne le réactive pas d'elle-même, la description devient « Lancement désactivé dans les réglages du système : c'est là qu'il peut être réactivé. En attendant, le suivi ne démarre qu'à l'ouverture de Temps de Jeu. » et le bandeau au repos porte le lien « Lancement au démarrage désactivé », qui ouvre les Réglages ; ce lien disparaît une fois les Réglages ouverts, ou dès que le système le réautorise.
- **Ligne de jeu** : clic pour ouvrir la fiche ; clic droit, ou « … » au survol et au focus à une place réservée, pour le menu Corriger. Le fond du survol déborde de 12 px de chaque côté, le contenu ne bouge pas. Au clavier, Entrée ouvre la fiche et les flèches haut et bas passent d'une ligne à l'autre (seules les lignes visibles sont dessinées : Tab n'atteint pas les autres) ; l'anneau de focus est tracé à l'intérieur de la ligne. Au retour de la fiche, le focus revient sur la ligne du jeu. Une session de l'Historique ouvre aussi la fiche : l'onglet Historique reste alors actif, le lien de retour s'appelle « Historique » et le focus revient sur la session.
- **Barres** : valeur écrite au-dessus de chaque barre, hauteur fixe de 140 px, échelle donnée par la plus haute barre avec un plancher d'une heure. Colonnes réparties sur toute la largeur, barre plafonnée à 64 px (72 dans l'historique et la fiche). Emplacements vides gardés : 7 jours, 8 semaines remplies par la droite, 12 mois. Douze mois, ou semaines et jours dès 100 h : heures arrondies sans unité sous une légende qui prend la place de la marge au-dessus du graphique (« Par jour, en heures » sur l'accueil, « En heures » sur la fiche, dont le titre dit déjà « par semaine »), valeur exacte en infobulle.
- **Calendrier** : jour à 0 min en case creuse, quatre teintes relatives à la plus grosse journée du mois (échelle d'au moins 2 h), jour à venir ou d'avant le suivi réduit à son numéro. Jour affiché : 2 px de `text_primary`, 1 px de fond, puis la teinte. Aujourd'hui : numéro gras et trait d'accent sous la case. Au clavier, la sélection suit le focus.
- **Flèches de période** : désactivées quand il n'y a rien avant le début du suivi ou après la période en cours. Dans la vue Année, les cinq jeux les plus joués, puis « et 4 autres jeux en 2026 », qui déplie la liste sur place comme sur l'accueil ; changer de période la replie.
- **Message** : en bas à gauche du contenu, à 24 px du bas de la fenêtre, 480 px au plus, deux lignes au plus (règle de rédaction : un texte plus long passe à la ligne, il n'est jamais coupé), 8 secondes à l'écran ; le délai s'arrête sous le pointeur ou fenêtre inactive. Sans bouton, ses marges sont égales. Il dit aussi ce qui n'a pas eu lieu : un réglage que le suivi refuse ou laisse sans réponse revient à sa valeur, et le message le dit (« L'accès à Internet est resté actif : le changement n'a pas pu être enregistré. », ou « coupé ») ; il se retire si le réglage finit par être écrit. Une seule phrase pour les deux causes : quand le suivi est arrêté, le bandeau le dit déjà.
- **Message d'annulation** (le message avec « Annuler ») : pas de fenêtre de confirmation, sauf pour « Tout effacer… » ; l'action s'applique et un message, en bas à gauche du contenu, propose de l'annuler pendant 8 secondes (480 px au plus, deux lignes au plus). Ctrl+Z ou Cmd+Z fait de même. Plusieurs actions dans le délai : un seul message qui les compte, et le bouton devient « Tout annuler ». Les suppressions et les écarts se défont tous au clic, chacun dans son propre délai ; les fusions et séparations se défont ensuite, de la plus récente à la plus ancienne : une fusion se défait après la suppression du jeu qui l'a reçue. Seules les actions que le suivi sait défaire passent par ce message : « C'est un jeu » et « Proposer de nouveau » ne se défont pas (contracts/ipc.md). Leur message n'a pas de bouton, n'entre pas dans le compte des actions à défaire et attend que le message qui défait s'en aille : il n'y a donc jamais de message mêlé comme « 3 programmes classés : 1 jeu, 2 écartés. ». « Supprimer le jeu » (menu Corriger, sous un séparateur, en `danger`) passe par ce message : « Astérie supprimé avec son historique. Il sera de nouveau suivi s'il est relancé. » ; si le jeu tourne à ce moment-là, « Astérie supprimé avec son historique. Sa session en cours repart de zéro. » ; plusieurs jeux supprimés dans le délai, dont celui qui tourne : « 2 jeux supprimés avec leur historique. Celui qui tourne repart de zéro ; les autres seront de nouveau suivis s'ils sont relancés. » Dans le menu, deux infobulles disent la différence : « Ce n'est pas un jeu », « Erreur de détection : efface ses sessions ; il ne sera plus suivi. » ; « Supprimer le jeu », « Efface son historique ; il sera de nouveau suivi s'il est relancé. » Ctrl+Z annule l'action tant que le message est affiché, même si le focus est dans un champ de saisie. Une annulation qui n'aboutit pas le dit, par sorte quand toutes les actions sont de la même (« 2 sessions sont restées supprimées : l'annulation n'a pas abouti. », de même pour des jeux supprimés, écartés, fusionnés ou séparés), sinon « 3 modifications sont restées en place : l'annulation n'a pas abouti. »
- **Défaire une fusion** (FR-025) : le menu Corriger d'un jeu issu d'une fusion gagne une entrée par jeu absorbé, « Séparer Prototype Lumen », icône `split` ; au-delà de trois, une seule entrée « Séparer… » ouvre leur liste, titrée « Jeux fusionnés avec Astérie », titre aligné sur les icônes des entrées. Un nom long est coupé par la fin, nom complet en infobulle, à côté du menu ; le menu ne dépasse pas 320 px. Le jeu séparé retrouve son nom, sa jaquette et ses sessions d'origine ; le message « Prototype Lumen et Astérie sont de nouveau séparés. » propose « Annuler », qui refait la fusion. La recherche de Jeux trouve aussi un jeu par le nom d'un jeu qu'il a absorbé.
- **Menu Corriger de la fiche** (FR-020, FR-022, FR-023, FR-025, FR-026) : le crayon « Renommer » (fantôme) et le « … » « Corriger » (secondaire), 32 × 32, à place fixe en haut à droite de l'en-tête : un nom long passe à la ligne sans les déplacer. Entrées, dans l'ordre, avec leur icône : « Renommer » (`pencil`), « Fusionner avec… » (`merge`, seulement s'il existe un autre jeu), les « Séparer » (`split`), « Ce n'est pas un jeu » (`ban`, seulement si le jeu a un programme à écarter), un séparateur, « Supprimer le jeu » (`trash`). Les noms, dans les titres et les entrées, n'ont pas de guillemets. Le menu s'ouvre 4 px sous son bouton, bord droit sur son bord droit, de 216 px à 320 px ; le focus va à sa première entrée, que l'ouverture vienne de la souris ou du clavier. Flèches, Début et Fin passent d'une entrée à l'autre sans sortir ; Tab, Maj+Tab, Échap ou un clic ailleurs le ferment et rendent le focus au bouton ; le même bouton le referme ; le second clic d'un double clic ne décide rien. Le bouton dont le menu est ouvert est enfoncé (fond `bg_hover`, contour `border_strong`) et ne montre pas son infobulle, en haut comme sur une session. « Renommer » : le nom devient un champ de 36 px de haut, 420 px au plus, au corps `title` (20/600) comme le nom, posé sur la ligne du nom sans rien déplacer dessous ; libellé « Nom du jeu » juste au-dessus, texte entier sélectionné ; un second « Renommer » avant la réponse part du nom envoyé ; Entrée ou le focus parti ailleurs valide, Échap annule ; un nom vide ou inchangé garde l'ancien sans rien demander ni rien dire ; le nouveau nom s'affiche aussitôt, et un refus le dit : « Astérie garde son nom : le changement n'a pas pu être enregistré. ». « Fusionner avec… » : panneau titré « Fusionner Prototype Lumen avec », la légende « Le jeu choisi garde son nom et sa jaquette. » dessous (12 px, `text_tertiary`), puis le champ de recherche, anneau séparé par 2 px de `bg_raised`, et la liste, jaquettes alignées sur la loupe ; Tab et Maj+Tab le ferment comme Échap. La fiche devient celle du jeu gardé, focus sur son lien de retour, et le message « Prototype Lumen fusionné avec Astérie. » propose « Annuler », qui sépare de nouveau les deux jeux. Si Prototype Lumen avait déjà absorbé d'autres jeux, la séparation ne serait pas l'inverse exact : le message n'a pas de bouton et finit par « « Séparer », dans Corriger, le défait. » « Supprimer le jeu » et « Ce n'est pas un jeu » ramènent à l'onglet d'où la fiche a été ouverte ; dans Jeux, le focus va à la ligne qui prend sa place, ou à la précédente ; sans ligne où se poser, au champ de recherche s'il filtre, sinon à l'onglet, dans la barre. Le jeu quitte aussitôt Jeux et la liste de « Fusionner avec… », sans attendre la fin du délai d'annulation. Chaque session close a son « … » fantôme, « Actions sur la session », dans la place réservée ; une session en cours n'en a pas. Son menu n'a qu'une entrée, « Supprimer la session », en `danger` : la ligne part, le focus passe au « … » de la suivante, ou de la précédente pour la dernière, ou au « … » de l'en-tête ; message « Session supprimée. », puis « 2 sessions supprimées. ». Une demande refusée ou sans réponse le dit, sur le modèle « … : la demande n'a pas pu être enregistrée. », et ce qu'elle avait retiré revient. La réponse du suivi parle du jeu visé, même si une autre fiche est ouverte entre-temps. Dans les messages, un nom de jeu est coupé à 32 caractères.
- **Fenêtre de confirmation** : une seule dans l'app, pour « Tout effacer… » dans les Réglages, parce que l'effacement est définitif (FR-026). 420 px de large au plus, centrée, à 24 px au moins des bords ; fond `bg_raised`, contour `border_strong`, rayon lg, ombre ; le reste de l'app est voilé (noir à 60 %, 40 % en thème clair), sans flou (`veil`) ; elle apparaît et disparaît d'un coup. Titre « Effacer toutes les données ? », ce qui part, ce qui reste (les réglages, le suivi), puis « Cet effacement est définitif. » sur sa propre ligne en `text_primary` ; boutons « Annuler » (focus à l'ouverture) et « Tout effacer » en `danger`. Tab tourne entre les deux boutons, Échap et un clic sur le voile annulent ; après « Annuler », le focus revient au bouton « Tout effacer… ». Après l'effacement, l'écran reste sur Réglages, un message sans bouton dit « Toutes les données ont été effacées. » pendant 8 secondes et le focus va au titre « Réglages », sans anneau. Si un jeu tourne, il reste suivi : sa session repart de zéro et « Tout effacer… » reste actif ; sinon le bouton est désactivé et l'accueil revient à son état de premier lancement. Pendant la demande, « Tout effacer… » est désactivé. Une demande refusée ou sans réponse le dit, sans bouton : « Rien n'a été effacé : la demande n'a pas pu être enregistrée. », et le bouton redevient actif. Le message de réussite prend la place de tout autre message, affiché ou en attente : ce qu'ils proposaient de défaire n'existe plus.
- **Champ de recherche** (Jeux, dès deux jeux) : 220 × 32, fond `bg_surface`, contour `border_strong`, loupe de 16 px, croix dans une cible de 32 px ; à gauche du tri, dans le bloc d'en-tête fixe ; même champ que dans « Fusionner avec… ». La liste se filtre à chaque frappe, d'un coup, sur le nom du jeu, sans tenir compte des majuscules, des accents ni des ligatures (« coeur » trouve « Cœur ») ; le compteur devient « 2 sur 9 jeux ». Ctrl+F ou Cmd+F y place le focus, flèche Bas passe à la première ligne, Entrée ouvre le premier résultat, Échap vide le champ, un second Échap rend le focus à la liste. La croix (« Vider la recherche ») n'existe que si le champ contient du texte et reste hors de l'ordre de tabulation ; après elle, le focus revient dans le champ. La recherche survit à un aller-retour vers la fiche d'un jeu et s'efface quand on change d'onglet. Le champ reste affiché tant qu'il filtre ou qu'il a le focus, même si une fusion ne laisse qu'un jeu. Sans résultat, les en-têtes de colonnes restent : « Aucun jeu ne correspond à « donjon ». » (saisie coupée à 24 caractères) et un bouton « Afficher tous les jeux ». Curseur de saisie : trait de 1 px en `text_primary`, 16 px de haut, fixe ; sélection sur fond `data_bar`. Dans « Fusionner avec… », Échap vide le champ s'il contient du texte, sinon ferme le menu.
- **Programmes écartés** (FR-024) : dans les Réglages, le réglage « Programmes écartés » (« Les programmes marqués « Ce n'est pas un jeu ». ») a pour contrôle le lien « 3 programmes », qui ouvre leur liste, ou le texte « Aucun ». L'écran appartient à l'onglet Réglages, son lien de retour s'appelle « Réglages » et y ramène le focus sur ce lien ; si la liste a été vidée, le réglage dit « Aucun » et le focus va au titre « Réglages », sans anneau, comme après « Tout effacer ». À l'ouverture, le focus est sur le lien de retour, comme sur « Programmes non reconnus » et la fiche d'un jeu : Tab mène à la première ligne. Lu, le lien dit « Programmes écartés : 3 programmes ». Les noms sont triés sans tenir compte des majuscules, leurs nombres dans l'ordre des nombres (« outil-9.exe » avant « outil-10.exe ») ; un nom long est coupé au milieu, nom complet en infobulle. Un écart encore dans son délai d'annulation n'y entre qu'à l'échéance : jusque-là, c'est « Annuler » qui sert. « Proposer de nouveau » s'applique tout de suite : la ligne part, le focus passe à la ligne suivante, ou à la précédente si c'était la dernière, ou au lien de retour, et un message sans bouton dit « obs64.exe sera de nouveau proposé à son prochain lancement. ». Rien ne se défait : le suivi rend le programme aux programmes non reconnus, où il ne paraît qu'à son prochain lancement, avec le temps de ce lancement ; un catalogue qui le connaît n'en refait pas un jeu d'office. Une demande refusée ou sans réponse ramène la ligne, et le message le dit : « obs64.exe est resté écarté : la demande n'a pas pu être enregistrée. » ; il se retire si la demande finit par être écrite, et ce qui suit attend qu'il s'en aille. Liste vide : « Aucun programme écarté. Un programme marqué « Ce n'est pas un jeu » apparaîtra ici. » Au clavier, la liste défile pour montrer la ligne qui prend le focus.
- **Défilement** : onglets et bandeau fixes, le reste défile d'un bloc ; sur Jeux et Programmes écartés, le bloc d'en-tête reste fixe et seules les lignes défilent ; un filet de 1 px `border_subtle` sous l'en-tête marque le bord sous lequel elles passent. Barre dessinée par l'app : pouce de 8 px, `data_bar`, `text_secondary` au survol.
- **Infobulle** : apparaît d'un coup après 400 ms, sans délai d'un élément à son voisin ; ne répète jamais un texte visible. Ancrée à l'élément : sous lui, alignée sur son bord gauche (bord droit pour une icône en bout de barre), jamais par-dessus, à 8 px au moins des bords de la fenêtre, 360 px de large au plus, texte `small` (13 px), ombre `shadow`. Si elle dépassait le bas de la fenêtre moins 8 px, elle se pose au-dessus de l'élément (bas à 4 px de son haut). Le nom coupé d'un jeu du jour passe sous les trois lignes réservées, bord gauche sur le nom. Dans le graphique, la colonne entière (barre et jour) la porte. Dans un menu, l'infobulle d'une entrée se pose à côté du menu, bord droit à 8 px de son bord gauche, haut aligné sur l'entrée, ou à droite faute de place : elle ne couvre jamais les entrées voisines et ne dit que le nom entier.
- **Bloc « Tout est prêt »** : tant qu'aucune session n'est mesurée. Si un programme non reconnu attend, sa deuxième ligne devient un lien vers l'écran des programmes.
- **Zone de notification** : popover dessiné par l'app ; menu natif seulement là où le bureau n'accepte que cela, avec les mêmes lignes. Le menu natif, dans l'ordre : « En cours : Hades, 1 h 12 » ou « Suivi actif : aucun jeu en cours », « Aujourd’hui : 2 h 05 » (ces deux lignes grisées, nom coupé à 32 caractères), un séparateur, « Ouvrir Temps de Jeu », « Quitter et arrêter le suivi ». Sous Linux, le clic principal ouvre l'app et le menu vient du clic secondaire. Sous Windows et macOS, le clic principal ouvre le popover (`temps-de-jeu --popover`, 312 px de large) centré sur l'icône, au-dessus d'une barre en bas de l'écran et dessous sinon, jamais hors de la zone utile. Sa fenêtre a la hauteur du panneau dans l'état vu au clic (228 px en jeu, 168 px sinon) et le panneau la remplit : sous Windows, un fond transparent reste teinté. Une session qui commence popover ouvert agrandit la fenêtre du côté opposé à l'icône ; une qui finit laisse le panneau à sa hauteur. Un second clic, Échap, une action ou la perte du focus le ferment. Le menu natif reste au clic principal tant que VoiceOver est actif, et Ctrl-clic l'ouvre sous macOS. Sans liaison avec l'agent, le bloc du haut dit « Suivi à l'arrêt · Temps non mesuré » (ou « Suivi actif · Redémarrer Temps de Jeu » pour une autre version), et le temps du jour vient de la base, « non disponible » sans base : jamais un zéro inventé. Si deux ouvertures de suite dépassent 300 ms ou échouent, le clic principal montre le menu natif à la place. L'infobulle de l'icône dit « Temps de Jeu », puis le jeu en cours avec son nom entier pendant une session.
- **Icône de zone de notification** : un cadran, anneau et aiguille vers deux heures (rayon 0,40, trait 0,11 du côté de l'icône, aiguille arrêtée à 1,9 trait de l'anneau, moyeu 0,09). Pendant une session, l'aiguille laisse place au point « En cours », plein, de rayon 0,19 : la forme change, pas seulement la couleur. Le thème de la barre étant inconnu, l'anneau est #747D87 et le point #D9560A, entre les tokens des deux thèmes, à 3:1 au moins sur une barre claire comme sombre : à revoir si `accent` ou `data_bar` changent. Sous macOS, image gabarit (seule l'opacité compte, la barre des menus la colore).

## 5. Écriture

- Durées : « 2 h 05 », « 41 min », « moins de 1 min », « 0 min » pour zéro. Dans le graphique de la semaine, faute de place : « < 1 min » ; la valeur exacte est dans l'infobulle. Heure d'horloge au format du système : « 20:12 », ou « 8:12 PM » sur 12 heures (AM et PM en capitales dans les deux langues, sans zéro initial, espace insécable avant ; l'espace fine manque aux fontes) ; pour une session commencée un autre jour : « depuis le 13 oct., 10:16 » ou « depuis le 13 oct., 10:16 AM ».
- Tournures impersonnelles, ni tu ni vous. Aucun jugement, aucun objectif.
- Écarts : « 2 h 25 de plus que la semaine dernière à ce stade », « Autant que… » sous une minute d'écart, rien si la période précédente n'existe pas (ou n'a pas été suivie dès son premier jour). Dans l'Historique, la période nomme celle d'avant : « que la semaine précédente », « qu'en octobre », « qu'en 2025 », suivis de « à ce stade » pour la période en cours.
- Termes fixés : « Programmes non reconnus », « Programmes écartés », « Proposer de nouveau », « Jeu ouvert » (temps pendant lequel le jeu est resté ouvert), « Avant le suivi », « Suivi actif », « Suivi à l'arrêt » (l'agent n'est plus joignable : point creux, « Le temps de jeu n'est pas mesuré »). Si l'agent parle un autre protocole, le bandeau reste « Suivi actif » et dit « Redémarrer Temps de Jeu pour l'afficher ici ».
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

Treize candidats rejetés, avec leur raison, sur la même planche : ouverture de la fenêtre, changement d'onglet, croissance des barres, compteurs, survols, menus, sélection d'un jour, premier lancement, flèches de période, bandeau, dépliage d'une liste, filtrage par la recherche, fenêtre de confirmation et son voile.

## 7. Réalisation en GPUI

Rien dans les maquettes ne demande ce que GPUI n'a pas : ni espacement des lettres, ni flou, ni ombre interne, ni dégradé radial, ni transformation d'un conteneur, ni outline.

À la charge de l'app, et dessiné en conséquence :

- **Lignes de base.** GPUI aligne les bas des boîtes de texte. Même interligne pour tous les textes d'une rangée ; quand deux corps se suivent, marge basse sur le plus petit, calculée avec les métriques des fontes (`font_metrics` dans les tokens). Avec un interligne de 1 : 8 px pour l'unité du hero, 3 px pour celle du display, 2 px entre une valeur de 24 et une de 40.
- **Barre de défilement** : GPUI fait défiler mais ne dessine pas de barre.
- **Champ de saisie** : le champ de recherche est à construire ou à prendre dans une bibliothèque, point à vérifier au plan technique.
- **Interruption d'une animation** : elle s'écrit à la main, la valeur courante devient le nouveau départ.
- **Déplacements** : marge animée pour la montée du message, position animée pour la pastille, hauteur animée et contenu rogné pour le repli d'une ligne.
- **Icône de zone de notification** : hors GPUI, dessinée par l'agent (`tray::dial::pixels`).

À vérifier au plan technique : chiffres tabulaires (`tnum`) d'Instrument Sans, sinon ces chiffres passent en Azeret Mono ; source du réglage « réduire les animations » sur chaque système ; premier plan sous Wayland, dont dépend l'état « Mesure moins fine sur ce système » ; fonte de repli pour les écritures non latines.

## 8. Données extrêmes

Les écrans ont été rendus avec quatre jeux de données en plus de la démonstration, à 820, 1120 et 1600 px : pire cas (noms très longs, 20 000 h, 240 jeux, 137 programmes écartés, journée de 14 h, session de moins d'une minute), tout à exactement 1, lundi matin (rien joué, jeu importé jamais relancé), premier lancement. Les règles qui en sortent sont dans `DESIGN.md`.

## 9. Décisions de produit

Onze questions étaient restées ouvertes à la fin de la relecture. Elles ont été tranchées le 6 décembre 2026.

| Sujet | Décision |
| --- | --- |
| Comparaison « à ce stade » | La période en cours est comparée à la précédente arrêtée au même jour et à la même heure |
| Sessions d'un jeu écarté | Effacées après les 8 secondes d'annulation, pas seulement sorties des statistiques (FR-020) |
| Programmes écartés | Seul leur nom est gardé, pour ne plus les proposer et pour les lister ; le principe III est à préciser en ce sens |
| Nom de l'onglet | « Jeux » ; « bibliothèque » reste le terme de la spec (FR-013) |
| Temps où le jeu tourne | « Jeu ouvert » à l'écran ; « temps lancé » reste le terme de la spec |
| Lancement automatique | « au démarrage de l'ordinateur » à l'écran ; l'app se lance à l'ouverture de session (FR-001) |
| Accès à Internet | Un seul interrupteur pour les jaquettes, les noms officiels et la vérification de mise à jour |
| Sessions de moins d'une minute | Enregistrées, comptées dans les totaux et affichées (« moins d'une minute ») |
| Session qui passe minuit | Comptée en entier le jour où elle commence |
| Grandes bibliothèques | Recherche dans Jeux ; pas de « tout écarter », les programmes se traitent un par un |
| Zone de notification | Popover dessiné par l'app ; menu natif seulement là où le système l'impose |
| Format des durées | « 2 h 05 », même s'il diffère de celui d'autres apps du même développeur |

Deux questions nées des ajouts du 6 décembre 2026 ont été tranchées le même jour. « Tout effacer » garde les réglages : les maquettes le disent déjà (« Les réglages sont conservés »), et le scénario 3 de la user story 7 comme FR-026, qui parlent d'« aucune donnée », sont à préciser en ce sens. Après « Tout effacer », le temps connu des launchers n'est pas réimporté : l'import de FR-032 reste celui du premier lancement.
