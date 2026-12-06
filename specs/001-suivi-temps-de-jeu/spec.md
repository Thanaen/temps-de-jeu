# Spécification fonctionnelle : Suivi automatique du temps de jeu

**Fonctionnalité** : `001-suivi-temps-de-jeu`
**Créée** : 2026-12-05
**Statut** : Clarifiée (session du 2026-12-05), prête pour `/speckit-plan`
**Entrée** : demande du porteur du projet, résumée : une application qui suit le temps de jeu d'un utilisateur sur sa machine et lui permet de consulter ses statistiques ; zéro configuration, détection propre du jeu lancé, expérience plus simple que les outils existants ; Windows, macOS et Linux.

Ce document décrit toute la v1 du produit. Les user stories sont classées par priorité : les stories P1 forment à elles seules un produit utilisable. Le plan pourra découper la suite en plusieurs livraisons.

## Vision en une phrase

On installe l'app, on l'oublie, on joue comme d'habitude. Quand on l'ouvre, on voit tout de suite combien on a joué, à quoi, et comment ça évolue. C'est un outil de mesure de soi : il observe et analyse, il ne restreint rien et n'agit jamais à la place de l'utilisateur.

## Glossaire

Ces termes ont un seul sens dans tout le document. Ce sont des termes de spécification, pas des libellés d'interface.

- **Temps lancé** : durée pendant laquelle le jeu tourne, de son lancement à sa fermeture.
- **Temps actif** : part du temps lancé où le jeu est au premier plan et où le joueur agit. Défini par FR-050. C'est la mesure affichée par défaut ; « temps de jeu » sans précision désigne le temps actif.
- **Temps antérieur** : temps de jeu total qu'un launcher connaissait avant l'installation de l'app, importé sans détail de session.
- **Programme non reconnu** : programme dont l'app n'est pas sûre qu'il soit un jeu, en attente de la décision de l'utilisateur.
- **Programme écarté** : programme que l'utilisateur a déclaré « pas un jeu ».
- **Faux positif** : programme qui n'est pas un jeu et dont le temps entre dans les statistiques. Un programme rangé parmi les non reconnus n'est pas un faux positif.

## Clarifications

### Session 2026-12-05

- Q : Quand l'app n'est pas sûre qu'un programme est un jeu, que fait-elle ? → R : Elle ne le compte pas dans les stats. Le programme va dans une catégorie à part, pour ne pas polluer les données, et l'utilisateur tranche (FR-008, FR-021).
- Q : Quel temps afficher par défaut ? → R : Le temps actif. Le temps lancé est enregistré aussi, mais reste secondaire (FR-050).
- Q : Au premier lancement, reprend-on le temps déjà connu des launchers ? → R : Oui, dans la mesure du possible, affiché à part (FR-032).
- Q : L'app peut-elle aller sur Internet pour les jaquettes et les noms officiels ? → R : Oui, sans compte et sans envoyer l'historique, avec une option pour couper, et avec un cache agressif pour limiter les échanges (FR-034 à FR-036).
- Q : Faut-il des limites ou des objectifs de temps de jeu ? → R : Non. Outils d'analyse uniquement : pas de restrictions, pas d'actions (FR-040).

## Scénarios utilisateur et tests *(obligatoire)*

### User Story 1 : Le suivi se fait tout seul (Priorité : P1)

Le joueur installe l'app, l'ouvre une fois et ne règle rien. Il lance un jeu Steam, un jeu d'un autre launcher, puis un jeu connu installé à la main. Chaque session est enregistrée sous le bon nom, sans qu'il ait eu à ajouter quoi que ce soit.

**Pourquoi cette priorité** : c'est la promesse centrale du produit. Sans un suivi fiable et automatique, aucune stat n'a de valeur.

**Test indépendant** : sur une machine vierge, ouvrir l'app une fois, jouer à trois jeux de sources différentes, puis vérifier que les trois sessions existent sous le bon nom et que leur temps lancé est juste à la minute près.

**Scénarios d'acceptation** :

1. **Étant donné** une installation neuve, ouverte une fois, sans aucun réglage, **quand** l'utilisateur lance un jeu de sa bibliothèque Steam, **alors** une session apparaît sous le nom officiel du jeu dans les 30 secondes.
2. **Étant donné** un jeu lancé hors de tout launcher et que l'app sait reconnaître, **quand** il tourne, **alors** une session est enregistrée sous un nom lisible.
3. **Étant donné** un programme lancé hors de tout launcher et sur lequel l'app hésite, **quand** il tourne, **alors** il n'entre dans aucune stat et apparaît parmi les programmes non reconnus, avec le temps observé.
4. **Étant donné** un navigateur, un IDE ou un lecteur vidéo en plein écran, **quand** il tourne, **alors** aucune session de jeu n'est créée.
5. **Étant donné** une session en cours, **quand** le jeu est fermé ou plante, **alors** la session se termine et sa durée est enregistrée.
6. **Étant donné** que la fenêtre de l'app est fermée, **quand** l'utilisateur joue, **alors** le suivi continue en arrière-plan.
7. **Étant donné** que l'utilisateur a redémarré sa machine, **quand** il lance un jeu sans avoir rouvert l'app, **alors** la session est enregistrée.

---

### User Story 2 : Voir en un coup d'œil combien j'ai joué (Priorité : P1)

Le joueur ouvre l'app. L'écran d'accueil lui dit combien il a joué aujourd'hui et cette semaine, à quels jeux, et quel jeu est en cours s'il y en a un.

**Pourquoi cette priorité** : c'est la raison d'ouvrir l'app. Avec la story 1, elle forme le produit minimal.

**Test indépendant** : avec un historique de sessions connu, ouvrir l'app et vérifier que les totaux du jour et de la semaine et le classement des jeux sont exacts.

**Scénarios d'acceptation** :

1. **Étant donné** des sessions dans la semaine, **quand** l'utilisateur ouvre l'app, **alors** il voit le temps du jour, le temps de la semaine et les jeux les plus joués de la semaine, sans aucun clic.
2. **Étant donné** un jeu en cours, **quand** l'utilisateur ouvre l'app, **alors** le jeu en cours et la durée de la session sont affichés et se mettent à jour.
3. **Étant donné** aucune session encore, **quand** l'utilisateur ouvre l'app, **alors** un état vide explique que le suivi est actif et qu'il n'y a rien à faire.
4. **Étant donné** un environnement qui fournit une zone de notification ou une barre des menus, **quand** l'utilisateur y ouvre le menu de l'app, **alors** il voit le jeu en cours et le temps du jour, et peut ouvrir la fenêtre.
5. **Étant donné** un OS réglé en français, **quand** l'app s'ouvre, **alors** elle est en français ; dans une langue non prise en charge, elle est en anglais.

---

### User Story 3 : La bibliothèque et la fiche d'un jeu (Priorité : P2)

Le joueur parcourt la liste de tous ses jeux, en choisit un et voit son temps de jeu, sa première et sa dernière session, l'évolution dans le temps et la liste de ses sessions.

**Pourquoi cette priorité** : c'est la stat la plus attendue après le total ; elle donne de la profondeur sans alourdir l'accueil.

**Test indépendant** : pour un jeu à l'historique connu, vérifier chaque chiffre de la fiche et sa place dans la bibliothèque selon chaque tri.

**Scénarios d'acceptation** :

1. **Étant donné** plusieurs jeux suivis, **quand** l'utilisateur ouvre la bibliothèque, **alors** il voit tous ses jeux et peut les trier par temps de jeu ou par date de dernière session.
2. **Étant donné** un jeu joué plusieurs fois, **quand** l'utilisateur ouvre sa fiche, **alors** il voit temps de jeu, nombre de sessions, session moyenne, première et dernière date de jeu, et temps lancé à titre secondaire.
3. **Étant donné** la fiche d'un jeu, **quand** l'utilisateur la consulte, **alors** une visualisation montre le temps joué par jour ou par semaine sur la période.
4. **Étant donné** un jeu dont les métadonnées ont été récupérées, **quand** il s'affiche, **alors** sa jaquette et son nom officiel sont utilisés.
5. **Étant donné** une machine sans connexion, ou l'accès réseau coupé par l'utilisateur, **quand** un jeu s'affiche, **alors** la fiche est complète avec le nom détecté et un visuel de remplacement.

---

### User Story 4 : L'historique et les tendances (Priorité : P2)

Le joueur veut voir son activité sur une période plus longue : un calendrier des jours joués et une comparaison avec la période précédente.

**Pourquoi cette priorité** : répond à « est-ce que je joue plus qu'avant ? », sans être nécessaire au produit minimal.

**Test indépendant** : avec trois mois d'historique, vérifier le calendrier et les comparaisons de périodes.

**Scénarios d'acceptation** :

1. **Étant donné** un historique de plusieurs mois, **quand** l'utilisateur ouvre l'historique, **alors** il voit un calendrier où l'intensité de chaque jour reflète le temps joué.
2. **Étant donné** un jour du calendrier, **quand** l'utilisateur le sélectionne, **alors** il voit les jeux et les sessions de ce jour.
3. **Étant donné** une période choisie (semaine, mois, année), **quand** elle s'affiche, **alors** l'écart avec la période précédente est indiqué.
4. **Étant donné** une session commencée avant minuit et finie après, **quand** le calendrier s'affiche, **alors** son temps est réparti entre les deux jours.

---

### User Story 5 : Corriger l'app quand elle se trompe (Priorité : P2)

L'app a compté un logiciel qui n'est pas un jeu, hésite sur un programme, ou affiche un mauvais nom. Le joueur corrige en un ou deux gestes, et l'app s'en souvient.

**Pourquoi cette priorité** : la détection ne sera jamais parfaite ; pouvoir corriger sans passer par les réglages protège la confiance (principe II de la constitution).

**Test indépendant** : écarter un programme compté à tort et vérifier que ses sessions sortent des stats et qu'il n'est plus compté ; le rétablir et vérifier que ses sessions reviennent ; renommer un jeu et vérifier que le nom est repris partout.

**Scénarios d'acceptation** :

1. **Étant donné** un programme compté à tort, **quand** l'utilisateur choisit « Ce n'est pas un jeu », **alors** ses sessions sortent des stats et il n'est plus suivi.
2. **Étant donné** un programme non reconnu, **quand** l'utilisateur indique « C'est un jeu », **alors** il devient un jeu suivi et le temps déjà observé entre dans ses stats.
3. **Étant donné** un programme non reconnu, **quand** l'utilisateur indique « Ce n'est pas un jeu », **alors** il devient un programme écarté, n'est plus proposé, et le temps observé est effacé.
4. **Étant donné** des programmes non reconnus en attente, **alors** l'app le signale discrètement dans sa fenêtre, sans notification système ni question pendant le jeu.
5. **Étant donné** un programme écarté par erreur, **quand** l'utilisateur le rétablit depuis la liste des programmes écartés, **alors** il est de nouveau suivi et ses anciennes sessions, s'il en avait, reviennent dans les stats.
6. **Étant donné** un jeu au nom technique (par exemple un nom d'exécutable), **quand** l'utilisateur le renomme, **alors** le nouveau nom s'affiche partout.
7. **Étant donné** deux entrées qui désignent le même jeu, **quand** l'utilisateur les fusionne, **alors** il ne reste qu'un jeu qui cumule leurs sessions.
8. **Étant donné** une session erronée, **quand** l'utilisateur la supprime, **alors** elle disparaît des stats.

---

### User Story 6 : Retrouver mon historique passé (Priorité : P3)

Au premier lancement, l'app reprend le temps de jeu déjà connu des launchers installés, pour ne pas démarrer d'une page blanche.

**Pourquoi cette priorité** : rend l'app utile dès le premier jour, mais n'est pas nécessaire au suivi.

**Test indépendant** : sur une machine où Steam a déjà servi, vérifier qu'au premier lancement chaque jeu affiche son temps antérieur, distinct du temps mesuré par l'app.

**Scénarios d'acceptation** :

1. **Étant donné** des launchers qui connaissent un temps de jeu, **quand** l'app démarre pour la première fois, **alors** ce temps est importé comme temps antérieur, par jeu, sans détail par session.
2. **Étant donné** un temps antérieur, **quand** il s'affiche, **alors** il est clairement séparé du temps mesuré par l'app et n'apparaît pas dans le calendrier.
3. **Étant donné** un launcher dont le temps de jeu n'est pas lisible sur la machine, **quand** l'app démarre, **alors** l'import est ignoré pour ce launcher, sans erreur ni message bloquant.

---

### User Story 7 : Exporter et effacer mes données (Priorité : P3)

Le joueur exporte tout son historique dans un fichier ouvert pour le garder ou l'analyser ailleurs. Il peut aussi effacer un jeu, ou tout.

**Pourquoi cette priorité** : les données appartiennent à l'utilisateur (principe VII), mais on peut utiliser l'app sans jamais exporter.

**Test indépendant** : exporter, relire le fichier et y retrouver toutes les sessions ; effacer un jeu et vérifier qu'il n'en reste rien.

**Scénarios d'acceptation** :

1. **Étant donné** un historique, **quand** l'utilisateur exporte, **alors** il obtient au choix un fichier CSV ou un fichier JSON qui contient toutes les sessions, avec les champs de l'entité Session, et les temps antérieurs.
2. **Étant donné** un jeu suivi, **quand** l'utilisateur le supprime et confirme, **alors** le jeu et toutes ses sessions sont effacés.
3. **Étant donné** un historique, **quand** l'utilisateur demande à tout effacer et confirme, **alors** il ne reste aucune donnée de jeu sur la machine.

---

### Cas limites

Chaque cas renvoie à l'exigence qui le tranche.

- Deux jeux lancés en même temps : FR-052.
- Jeu en pause, minimisé ou laissé ouvert sans jouer : FR-050.
- Jeu joué à la manette, sans clavier ni souris : FR-051.
- Mise en veille ou hibernation pendant une session : FR-053.
- Session à cheval sur minuit, changement d'heure ou de fuseau : FR-054.
- Plusieurs comptes utilisateur ouverts sur la même machine : FR-055.
- L'OS exige un consentement et l'utilisateur le refuse, ou l'environnement ne permet pas de savoir quelle fenêtre est au premier plan (certains bureaux Linux sous Wayland) : FR-056.
- Jeu lancé par un émulateur, par Proton ou par Wine : FR-057.
- Crash de l'app ou coupure de courant pendant une session : FR-007.
- Launcher qui reste ouvert sans qu'un jeu tourne (Steam, Battle.net) : FR-004.
- Même jeu installé par deux launchers : FR-003.
- Pas de connexion Internet : FR-036 et FR-037 ; les métadonnées manquantes sont demandées plus tard (FR-035).
- Environnement sans zone de notification (par exemple GNOME sans extension) : FR-014 ; le suivi n'est pas affecté et l'app s'ouvre comme n'importe quelle autre.
- L'utilisateur désactive le démarrage automatique depuis les réglages de l'OS : le suivi ne reprend qu'à l'ouverture de l'app, et l'app le signale dans sa fenêtre.

## Exigences *(obligatoire)*

### Exigences fonctionnelles

**Détection et suivi**
- **FR-001** : Après son premier lancement, le système DOIT suivre le temps de jeu sans aucune autre action de l'utilisateur, et DOIT se relancer en arrière-plan à chaque ouverture de session de l'OS.
- **FR-002** : Le système DOIT reconnaître les jeux lancés depuis les launchers suivants au minimum : Steam, Epic, GOG, Battle.net, EA et Ubisoft sur Windows ; Steam (y compris Proton), Lutris et Heroic sur Linux ; Steam et l'App Store sur macOS. Il DOIT aussi reconnaître les jeux lancés directement lorsqu'il sait les identifier.
- **FR-003** : Le système DOIT associer chaque session au nom lisible du jeu, et regrouper sous un même jeu ses différents exécutables et ses différentes sources.
- **FR-004** : Le système NE DOIT PAS compter comme jeu un logiciel qui n'en est pas un (navigateur, outil de développement, bureautique, lecteur vidéo, launcher sans jeu en cours), même en plein écran.
- **FR-005** : Le début d'une session DOIT correspondre au lancement réel du jeu et sa fin à sa fermeture réelle. La session DOIT apparaître dans l'app au plus 30 secondes après le lancement, et se clore au plus 30 secondes après la fermeture.
- **FR-006** : Le système DOIT enregistrer pour chaque session les champs de l'entité Session.
- **FR-007** : Le système DOIT enregistrer les sessions au fil de l'eau ; un arrêt brutal de l'app ou de la machine NE DOIT PAS faire perdre plus d'une minute de la session en cours, ni aucune session terminée.
- **FR-008** : En cas de doute sur un programme, le système NE DOIT PAS le compter dans les stats. Il DOIT le ranger parmi les programmes non reconnus, avec le temps observé, jusqu'à ce que l'utilisateur tranche.
- **FR-009** : Le système NE DOIT PAS interrompre l'utilisateur au sujet d'un programme non reconnu.

**Consultation**
- **FR-010** : L'écran d'accueil DOIT afficher sans interaction : temps du jour, temps de la semaine, jeux les plus joués de la semaine, jeu en cours.
- **FR-011** : Le système DOIT proposer une fiche par jeu : temps de jeu, nombre de sessions, session moyenne, première et dernière date, évolution dans le temps, liste des sessions, temps lancé et temps antérieur à titre secondaire.
- **FR-012** : Le système DOIT proposer un historique en calendrier et une vue par période (semaine, mois, année) avec comparaison à la période précédente.
- **FR-013** : Le système DOIT proposer une bibliothèque listant tous les jeux suivis, triable par temps de jeu et par date de dernière session.
- **FR-014** : Là où l'environnement fournit une zone de notification (Windows, Linux) ou une barre des menus (macOS), l'app DOIT y rester accessible, avec le jeu en cours et le temps du jour.
- **FR-015** : L'app DOIT être disponible en français et en anglais, et suivre par défaut la langue de l'OS.

**Corrections**
- **FR-020** : L'utilisateur DOIT pouvoir déclarer « pas un jeu » un programme suivi. Ses sessions DOIVENT alors sortir de toutes les stats, et le programme NE DOIT PLUS être suivi.
- **FR-021** : Pour chaque programme non reconnu, l'utilisateur DOIT pouvoir indiquer « c'est un jeu » (le temps observé entre alors dans les stats) ou « pas un jeu » (le temps observé est effacé et le programme n'est plus proposé).
- **FR-022** : L'utilisateur DOIT pouvoir renommer un jeu.
- **FR-023** : L'utilisateur DOIT pouvoir supprimer une session.
- **FR-024** : L'utilisateur DOIT pouvoir consulter la liste des programmes écartés, en rétablir un (ses anciennes sessions, s'il en avait, reviennent dans les stats) ou l'en effacer définitivement avec ses sessions.
- **FR-025** : L'utilisateur DOIT pouvoir fusionner deux entrées qui désignent le même jeu.
- **FR-026** : L'utilisateur DOIT pouvoir supprimer un jeu avec tout son historique, et effacer l'ensemble de ses données, après confirmation.

**Données et réseau**
- **FR-030** : Toutes les données de jeu DOIVENT rester sur la machine. Le système NE DOIT envoyer aucune donnée d'usage ni d'historique, et NE DOIT demander aucun compte.
- **FR-031** : Le système DOIT permettre l'export complet de l'historique, en CSV et en JSON : toutes les sessions avec les champs de l'entité Session, et les temps antérieurs.
- **FR-032** : Au premier lancement, le système DOIT importer comme temps antérieur le temps de jeu connu des launchers, lorsqu'il est lisible sur la machine. Un launcher dont le temps n'est pas lisible DOIT être ignoré sans erreur.
- **FR-034** : Le système PEUT récupérer sur Internet la jaquette et le nom officiel des jeux reconnus. Ces requêtes NE DOIVENT contenir que ce qui identifie le jeu demandé, jamais de temps de jeu ni d'identifiant de l'utilisateur. Le service interrogé voit nécessairement l'adresse IP de la machine et le jeu demandé ; l'app DOIT le dire à l'endroit où l'accès réseau se règle.
- **FR-035** : Une fois les métadonnées d'un jeu récupérées, le système NE DOIT PAS les redemander, sauf si l'utilisateur le demande. Une récupération échouée PEUT être retentée plus tard.
- **FR-036** : L'utilisateur DOIT pouvoir couper tout accès réseau de l'app par un seul réglage ; l'app DOIT alors rester entièrement fonctionnelle.
- **FR-037** : La détection des jeux DOIT fonctionner sans réseau, et la liste des programmes qui tournent NE DOIT jamais quitter la machine.

**Posture du produit**
- **FR-040** : Le système NE DOIT PAS restreindre, bloquer, alerter ni agir sur les jeux ou sur l'utilisateur. Il DOIT présenter les chiffres sans jugement de valeur.
- **FR-041** : Le système DOIT fonctionner sans droits administrateur. Il NE DOIT PAS s'injecter dans un jeu, lire sa mémoire, afficher quoi que ce soit par-dessus, ni installer de pilote.
- **FR-042** : Le système NE DOIT rien conserver sur les programmes que la détection écarte d'elle-même. D'un programme écarté par l'utilisateur, il NE DOIT conserver que de quoi le reconnaître, et ses sessions passées tant que l'utilisateur ne les efface pas (FR-024). Il NE DOIT lire ni le titre ni le contenu des fenêtres, ni les frappes au clavier ; de l'activité de l'utilisateur, il NE DOIT retenir que « actif » ou « inactif ».
- **FR-043** : Le système NE DOIT PAS envoyer de notification système.

**Mesure du temps**
- **FR-050** : Le temps actif d'une session DOIT compter les moments où le jeu est au premier plan et où l'utilisateur a agi dans les 5 dernières minutes. Quand une inactivité de plus de 5 minutes est constatée, le temps actif DOIT s'arrêter à la dernière action, pas 5 minutes après. Tous les chiffres affichés par défaut DOIVENT être en temps actif.
- **FR-051** : Une action à la manette DOIT compter comme une action de l'utilisateur, au même titre que le clavier et la souris.
- **FR-052** : Quand plusieurs jeux tournent en même temps, seul celui qui est au premier plan DOIT accumuler du temps actif.
- **FR-053** : À la mise en veille de la machine, la session en cours DOIT être close. Si le jeu tourne encore au réveil, une nouvelle session DOIT commencer.
- **FR-054** : Les totaux par jour DOIVENT suivre l'heure locale de la machine. Le temps d'une session à cheval sur minuit DOIT être réparti entre les deux jours. Le premier jour de la semaine DOIT suivre les réglages régionaux de l'OS.
- **FR-055** : Le système NE DOIT suivre que les programmes du compte utilisateur dans lequel il tourne.
- **FR-056** : Quand une mesure n'est pas possible (consentement refusé à l'OS, ou environnement qui ne dit pas quelle fenêtre est au premier plan), le système DOIT continuer avec ce qui reste mesurable et DOIT indiquer dans l'app ce qui est moins précis. Sans information de premier plan, le temps actif DOIT être le temps lancé hors périodes d'inactivité, et FR-052 ne s'applique pas.
- **FR-057** : Un jeu lancé par Proton ou par Wine DOIT être suivi comme un jeu. Un jeu lancé dans un émulateur DOIT être compté sous le nom de l'émulateur.

### Hors périmètre

Exclu par choix de produit, pas seulement en v1 :
- Limites de temps, alertes, contrôle parental, objectifs, toute forme de restriction ou d'action.

Exclu de la v1 :
- Synchronisation entre plusieurs machines, compte en ligne.
- Fonctions sociales (partage, classements, amis).
- Succès et trophées des jeux.
- Cloud gaming dans un navigateur, jeux mobiles.
- Identification du jeu joué à l'intérieur d'un émulateur.
- Lancer un jeu depuis l'app.
- Mise à jour automatique de l'app : le mode de distribution et de mise à jour reste à décider.

### Entités clés

- **Jeu** : un titre identifié de façon unique (nom affiché, nom officiel, jaquette éventuelle, sources connues), quels que soient le launcher et l'exécutable.
- **Programme** : un exécutable dans l'un de trois états : rattaché à un jeu, non reconnu, ou écarté.
- **Session** : une période continue pendant laquelle un jeu tourne. Champs : jeu, début, fin, temps actif, temps lancé, origine de la détection.
- **Temps antérieur** : un total par jeu et par launcher, importé, sans détail de session.
- **Correction utilisateur** : une décision de l'utilisateur (pas un jeu, c'est un jeu, renommage, fusion) que le système applique ensuite.
- **Métadonnées de jeu** : nom officiel et jaquette récupérés en ligne, conservés sur la machine.

## Critères de succès *(obligatoire)*

### Résultats mesurables

- **SC-001** : Sur un panel de 50 jeux, au moins 95 % sont détectés et nommés correctement sans aucune action de l'utilisateur. Le panel est une liste fixée et versionnée dans le dépôt, répartie entre les trois OS et les launchers de FR-002.
- **SC-002** : Sur une journée d'usage courant hors jeu (navigation, développement, bureautique, vidéo), aucun faux positif.
- **SC-003** : Le temps lancé enregistré pour une session s'écarte de moins d'une minute de sa durée réelle.
- **SC-004** : Un nouvel utilisateur voit sa première session enregistrée sans avoir ouvert un seul réglage.
- **SC-005** : Le temps du jour et les jeux les plus joués de la semaine sont lisibles moins de 3 secondes après l'ouverture de l'app.
- **SC-006** : Fenêtre fermée, le suivi consomme en moyenne moins de 1 % d'un cœur logique de CPU et moins de 50 Mo de mémoire résidente, mesurés sur une heure de jeu.
- **SC-007** : Une correction se fait en au plus 2 interactions depuis l'écran où l'erreur est visible, hors saisie du nouveau nom pour un renommage.
- **SC-008** : Hors demande explicite de l'utilisateur, l'app ne fait aucune requête réseau pour un jeu dont les métadonnées sont déjà sur la machine.

## Hypothèses

- Utilisateur cible : un joueur PC sur sa propre machine, qui veut savoir à quoi il joue.
- Windows 10+, macOS 13+ et Linux (X11 et Wayland) sont visés dès la v1.
- L'app s'installe sans droits administrateur là où le format de distribution le permet ; le choix des formats relève du plan.
- Une session de moins d'une minute de temps lancé est considérée comme un lancement raté et n'est pas conservée.
- La comparaison d'une période en cours se fait avec la même portion de la période précédente (un mercredi, la semaine en cours est comparée du lundi au mercredi de la semaine d'avant).
- L'app Xbox et le Game Pass ne font pas partie de la liste minimale de FR-002 ; leur prise en charge est à évaluer au plan.

Risques connus, à traiter au plan, OS par OS :

- **Premier plan et inactivité sous Linux** : sous Wayland, savoir quelle fenêtre est au premier plan et détecter l'inactivité dépendent du bureau utilisé. Le repli est fixé par FR-056.
- **Activité à la manette** (FR-051) : les moyens de la détecter depuis un programme en arrière-plan diffèrent selon l'OS. Volants, joysticks et longues cinématiques peuvent passer pour de l'inactivité.
- **Anti-triche** : certains systèmes anti-triche surveillent les programmes qui s'intéressent au jeu. Le plan devra choisir des moyens d'observation qui ne touchent pas au processus du jeu et les vérifier sur des jeux protégés.
- **Source des métadonnées** : elle doit fonctionner sans clé fournie par l'utilisateur et sans serveur du projet. S'il n'en existe pas pour tous les jeux, l'app affiche le nom détecté et un visuel de remplacement.
- **Formats en bac à sable** (Flatpak, Snap) : ils peuvent empêcher de voir les programmes de la machine.
