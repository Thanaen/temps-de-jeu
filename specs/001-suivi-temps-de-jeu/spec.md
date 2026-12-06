# Spécification fonctionnelle : Suivi automatique du temps de jeu

**Branche** : `001-suivi-temps-de-jeu`
**Créée** : 2026-12-05
**Statut** : Clarifiée (session du 2026-12-05), prête pour `/speckit.plan` et pour la design loop
**Entrée** : description de Clément : « Une application qui traque le temps de jeu d'un utilisateur sur une machine et propose de consulter ses statistiques de jeu. Zéro configuration, détection propre du jeu lancé, UX plus simple que Vaultime. Multi-OS, macOS compris. »

## Vision en une phrase

On installe l'app, on l'oublie, on joue comme d'habitude. Quand on l'ouvre, on voit tout de suite combien on a joué, à quoi, et comment ça évolue. C'est un outil de mesure de soi (« self-quantifying ») : il observe et analyse, il ne restreint rien et n'agit jamais à la place de l'utilisateur.

## Clarifications

### Session 2026-12-05

- Q : Quand l'app n'est pas sûre qu'un programme est un jeu, que fait-elle ? → R : Elle ne le compte pas dans les stats. Le programme va dans une catégorie à part, « Programmes non reconnus », pour ne pas polluer les données. L'utilisateur peut y dire « c'est un jeu » ou « ce n'est pas un jeu ».
- Q : Quel temps afficher par défaut ? → R : Le temps actif (jeu au premier plan, pas plus de 5 minutes sans aucune action). Le temps où le jeu est ouvert est enregistré aussi, mais reste secondaire.
- Q : Au premier lancement, reprend-on le temps déjà connu des launchers ? → R : Oui, dans la mesure du possible, affiché à part comme « avant le suivi ».
- Q : L'app peut-elle aller sur Internet pour les jaquettes et les noms officiels ? → R : Oui, sans compte et sans envoyer l'historique, avec une option pour couper, et avec un cache agressif pour limiter les échanges avec Internet.
- Q : Faut-il des limites ou des objectifs de temps de jeu ? → R : Non. Outils d'analyse uniquement : pas de restrictions, pas d'actions.

## Scénarios utilisateur et tests *(obligatoire)*

### User Story 1 : Le suivi se fait tout seul (Priorité : P1)

Clément installe l'app et ne règle rien. Il lance un jeu Steam, puis un jeu installé à la main, puis un jeu d'un autre launcher. Chaque session est enregistrée avec le bon nom de jeu, sans qu'il ait eu à ajouter quoi que ce soit.

**Pourquoi cette priorité** : c'est la promesse centrale du produit. Sans un suivi fiable et automatique, aucune stat n'a de valeur.

**Test indépendant** : installer l'app sur une machine vierge, jouer à trois jeux de sources différentes, vérifier que les trois sessions existent avec le bon nom et une durée juste à la minute près.

**Scénarios d'acceptation** :

1. **Étant donné** une installation neuve sans aucun réglage, **quand** l'utilisateur lance un jeu de sa bibliothèque Steam, **alors** une session démarre sous le nom officiel du jeu dans les 30 secondes.
2. **Étant donné** un jeu lancé hors de tout launcher, **quand** il tourne, **alors** l'app le reconnaît comme un jeu et l'enregistre sous un nom lisible.
3. **Étant donné** un navigateur, un IDE ou un lecteur vidéo en plein écran, **quand** il tourne, **alors** aucune session de jeu n'est créée.
4. **Étant donné** une session en cours, **quand** le jeu est fermé ou plante, **alors** la session se termine et sa durée est enregistrée.
5. **Étant donné** que l'app de stats est fermée (fenêtre), **quand** l'utilisateur joue, **alors** le suivi continue en arrière-plan.

---

### User Story 2 : Voir en un coup d'œil combien j'ai joué (Priorité : P1)

Clément ouvre l'app. L'écran d'accueil lui dit combien il a joué aujourd'hui et cette semaine, à quels jeux, et le jeu en cours s'il y en a un.

**Pourquoi cette priorité** : c'est la raison d'ouvrir l'app. Avec la story 1, elle forme le MVP.

**Test indépendant** : avec un historique de sessions connu, ouvrir l'app et vérifier que les totaux du jour et de la semaine et le classement des jeux sont exacts.

**Scénarios d'acceptation** :

1. **Étant donné** des sessions dans la semaine, **quand** l'utilisateur ouvre l'app, **alors** il voit le temps total du jour, de la semaine, et les jeux les plus joués de la semaine, sans aucun clic.
2. **Étant donné** un jeu en cours, **quand** l'utilisateur ouvre l'app, **alors** le jeu en cours et la durée de la session sont affichés et se mettent à jour.
3. **Étant donné** aucune session encore, **quand** l'utilisateur ouvre l'app, **alors** un état vide explique que le suivi est actif et qu'il n'y a rien à faire.

---

### User Story 3 : La fiche d'un jeu (Priorité : P2)

Clément clique sur un jeu et voit son temps total, sa première et sa dernière session, l'évolution de son temps de jeu dans le temps et la liste de ses sessions.

**Pourquoi cette priorité** : c'est la stat la plus demandée après le total ; elle donne de la profondeur sans complexifier l'accueil.

**Test indépendant** : pour un jeu avec un historique connu, vérifier chaque chiffre de la fiche.

**Scénarios d'acceptation** :

1. **Étant donné** un jeu joué plusieurs fois, **quand** l'utilisateur ouvre sa fiche, **alors** il voit temps total, nombre de sessions, session moyenne, première et dernière date de jeu.
2. **Étant donné** la fiche d'un jeu, **quand** l'utilisateur la consulte, **alors** une visualisation montre le temps joué par jour ou par semaine sur la période.
3. **Étant donné** la fiche d'un jeu, **quand** des métadonnées sont disponibles, **alors** la jaquette et le nom officiel sont affichés ; sinon la fiche reste complète avec le nom détecté et un visuel de remplacement.

---

### User Story 4 : L'historique et les tendances (Priorité : P2)

Clément veut voir son activité sur une période plus longue : un calendrier des jours joués, et une comparaison avec la semaine ou le mois précédent.

**Pourquoi cette priorité** : répond à « est-ce que je joue plus qu'avant ? », sans être nécessaire au MVP.

**Test indépendant** : avec trois mois d'historique, vérifier le calendrier et les comparaisons de périodes.

**Scénarios d'acceptation** :

1. **Étant donné** un historique de plusieurs mois, **quand** l'utilisateur ouvre l'historique, **alors** il voit un calendrier où l'intensité de chaque jour reflète le temps joué.
2. **Étant donné** un jour du calendrier, **quand** l'utilisateur le sélectionne, **alors** il voit les jeux et sessions de ce jour.
3. **Étant donné** une période choisie (semaine, mois, année), **quand** elle s'affiche, **alors** l'écart avec la période précédente est indiqué.

---

### User Story 5 : Corriger l'app quand elle se trompe (Priorité : P2)

L'app a compté un logiciel qui n'est pas un jeu, ou a raté un jeu, ou affiche un mauvais nom. Clément corrige en un geste, et l'app s'en souvient.

**Pourquoi cette priorité** : la détection ne sera jamais parfaite ; pouvoir corriger sans menu de réglages protège la confiance (principe II).

**Test indépendant** : marquer une app « pas un jeu » et vérifier que ses sessions disparaissent des stats et qu'elle n'est plus jamais comptée ; renommer un jeu et vérifier que le nom est repris partout.

**Scénarios d'acceptation** :

1. **Étant donné** un programme compté à tort, **quand** l'utilisateur choisit « Ce n'est pas un jeu », **alors** ses sessions sont retirées des stats et il n'est plus suivi.
2. **Étant donné** un jeu au nom technique (ex. nom d'exécutable), **quand** l'utilisateur le renomme, **alors** le nouveau nom s'affiche partout.
3. **Étant donné** un programme sur lequel l'app hésite, **quand** il tourne, **alors** il n'entre dans aucune stat et apparaît dans la catégorie à part « Programmes non reconnus », avec le temps observé.
4. **Étant donné** un programme de cette catégorie, **quand** l'utilisateur indique « C'est un jeu », **alors** il devient un jeu suivi et le temps déjà observé est récupéré dans ses stats.
5. **Étant donné** un programme de cette catégorie, **quand** l'utilisateur indique « Ce n'est pas un jeu », **alors** il disparaît de la catégorie et n'est plus jamais proposé.
6. **Étant donné** des programmes non reconnus en attente, **alors** l'app le signale discrètement dans sa fenêtre, sans notification système ni question pendant le jeu.

---

### User Story 6 : Retrouver mon historique passé (Priorité : P3)

Au premier lancement, l'app reprend le temps de jeu déjà connu des launchers installés (par exemple le temps total affiché par Steam), pour ne pas démarrer d'une page blanche.

**Pourquoi cette priorité** : rend l'app utile dès le premier jour, mais n'est pas nécessaire au suivi.

**Test indépendant** : sur une machine avec un compte Steam utilisé, vérifier qu'au premier lancement chaque jeu affiche son temps antérieur, distingué du temps suivi par l'app.

**Scénarios d'acceptation** :

1. **Étant donné** des launchers avec un temps de jeu connu, **quand** l'app démarre pour la première fois, **alors** ce temps est importé comme « temps avant suivi » par jeu, sans détail par session.
2. **Étant donné** un temps importé, **quand** il s'affiche, **alors** il est clairement séparé du temps mesuré par l'app et n'apparaît pas dans le calendrier.
3. **Étant donné** un launcher dont le temps de jeu n'est pas lisible sur la machine, **quand** l'app démarre, **alors** l'import est ignoré pour ce launcher sans erreur ni message bloquant (import au mieux).

---

### User Story 7 : Exporter mes données (Priorité : P3)

Clément exporte tout son historique dans un fichier ouvert pour le garder ou l'analyser ailleurs.

**Test indépendant** : exporter, relire le fichier, retrouver toutes les sessions.

**Scénarios d'acceptation** :

1. **Étant donné** un historique, **quand** l'utilisateur exporte, **alors** il obtient un fichier CSV ou JSON contenant toutes les sessions (jeu, début, fin, durée).

---

### Cas limites

- Deux jeux lancés en même temps : seul le jeu au premier plan accumule du temps actif.
- Jeu en pause, minimisé ou laissé ouvert sans jouer : le temps actif s'arrête (jeu plus au premier plan, ou plus de 5 minutes sans action) ; le temps lancé continue. Les jeux à la manette comptent comme actifs tant que la manette est utilisée.
- Pas de connexion Internet : l'app fonctionne normalement, avec les noms détectés et sans jaquettes ; les métadonnées manquantes sont récupérées plus tard, une seule fois.
- Mise en veille ou hibernation de la machine pendant une session : la session est coupée à l'entrée en veille, pas comptée pendant la veille.
- Crash de l'app ou coupure de courant pendant une session : la session est récupérée jusqu'au dernier instant connu (perte maximale : 1 minute).
- Jeu lancé via un émulateur, Proton/Wine, ou un service de cloud gaming dans un navigateur : l'émulateur et Proton/Wine sont gérés ; le cloud gaming dans un navigateur est hors périmètre v1.
- Launchers qui restent ouverts (Steam, Battle.net) : le launcher seul n'est jamais compté comme un jeu.
- Même jeu installé via deux launchers : un seul jeu dans les stats.
- Changement d'heure ou de fuseau : les totaux journaliers restent justes.
- Plusieurs sessions utilisateur sur la même machine : chaque compte OS a son propre suivi.
- L'OS exige un consentement pour une mesure (par exemple une autorisation système) et l'utilisateur refuse : le suivi continue avec ce qui reste mesurable, et l'app indique ce qui est moins précis.
- L'environnement ne permet pas de savoir quelle fenêtre est au premier plan (cas de certains bureaux Linux sous Wayland) : le temps actif est alors le temps où le jeu tourne, hors périodes d'inactivité, et l'app le signale.

## Exigences *(obligatoire)*

### Exigences fonctionnelles

**Détection et suivi**
- **FR-001** : Le système DOIT démarrer le suivi automatiquement après l'installation, sans aucune action de l'utilisateur, et se lancer à l'ouverture de session de l'OS.
- **FR-002** : Le système DOIT reconnaître les jeux lancés depuis les principaux launchers (au minimum Steam, Epic, GOG, et Battle.net, EA, Ubisoft sur Windows ; Lutris, Heroic et Steam/Proton sur Linux ; Steam et App Store sur macOS) ainsi que les jeux lancés directement.
- **FR-003** : Le système DOIT associer chaque session au nom lisible du jeu, et regrouper sous un même jeu ses différents exécutables et sources.
- **FR-004** : Le système NE DOIT PAS compter comme jeu les logiciels courants non ludiques (navigateurs, outils de développement, bureautique, lecteurs vidéo, launchers seuls), même en plein écran.
- **FR-005** : Le système DOIT commencer à compter une session dans les 30 secondes suivant le lancement du jeu et l'arrêter dans les 30 secondes suivant sa fermeture.
- **FR-006** : Le système DOIT enregistrer pour chaque session : jeu, début, fin, temps actif et temps lancé. Tous les chiffres affichés par défaut sont en temps actif : le jeu est au premier plan et l'utilisateur a agi (clavier, souris ou manette) dans les 5 dernières minutes. Le temps lancé reste consultable comme information secondaire.
- **FR-007** : Le système DOIT conserver les sessions de façon durable au fil de l'eau, avec une perte maximale d'une minute en cas d'arrêt brutal.
- **FR-008** : En cas de doute sur un programme, le système NE DOIT PAS le compter dans les stats. Il DOIT le ranger dans une catégorie à part, « Programmes non reconnus », en gardant le temps observé, jusqu'à ce que l'utilisateur tranche.
- **FR-009** : Le système NE DOIT PAS interrompre l'utilisateur pour un programme non reconnu (ni question pendant le jeu, ni notification système).

**Consultation**
- **FR-010** : L'écran d'accueil DOIT afficher sans interaction : temps du jour, temps de la semaine, jeux les plus joués de la semaine, jeu en cours.
- **FR-011** : Le système DOIT proposer une fiche par jeu (temps total, sessions, moyenne, première et dernière date, évolution, liste des sessions).
- **FR-012** : Le système DOIT proposer un historique en calendrier et une vue par période (semaine, mois, année) avec comparaison à la période précédente.
- **FR-013** : Le système DOIT proposer une bibliothèque listant tous les jeux suivis, triable par temps total et par date de dernière session.
- **FR-014** : L'app DOIT rester accessible depuis la zone de notification (Windows/Linux) ou la barre des menus (macOS), avec le jeu en cours et le temps du jour.

**Corrections**
- **FR-020** : L'utilisateur DOIT pouvoir marquer un programme « pas un jeu » ; ses sessions passées sont retirées des stats et il n'est plus suivi.
- **FR-021** : Depuis la catégorie « Programmes non reconnus », l'utilisateur DOIT pouvoir marquer un programme « c'est un jeu » (le temps déjà observé rejoint alors les stats) ou « pas un jeu » (il n'est plus proposé).
- **FR-022** : L'utilisateur DOIT pouvoir renommer un jeu et fusionner deux entrées qui désignent le même jeu.
- **FR-023** : L'utilisateur DOIT pouvoir supprimer une session.

**Posture du produit**
- **FR-040** : Le système NE DOIT PAS restreindre, bloquer, alerter ni agir sur les jeux ou sur l'utilisateur. Il mesure et présente des analyses, sans jugement de valeur, rien d'autre.
- **FR-041** : Le système DOIT fonctionner sans droits administrateur et NE DOIT PAS s'injecter dans les jeux, lire leur mémoire ni afficher quoi que ce soit par-dessus, afin de rester invisible pour eux et pour leurs systèmes anti-triche.
- **FR-042** : Le système NE DOIT PAS conserver d'information sur les programmes écartés comme n'étant pas des jeux, ni le contenu des fenêtres, ni les frappes au clavier ; de l'activité de l'utilisateur, il ne retient que « actif » ou « inactif ».
- **FR-043** : Le système N'ENVOIE PAS de notification système par défaut.

**Données**
- **FR-030** : Toutes les données de jeu DOIVENT rester sur la machine ; aucune donnée d'usage ni d'historique n'est envoyée, et l'app ne demande aucun compte.
- **FR-031** : Le système DOIT permettre l'export complet de l'historique en CSV et JSON.
- **FR-032** : Au premier lancement, le système DOIT importer, au mieux, le temps de jeu connu des launchers comme « temps avant suivi », affiché à part du temps mesuré. Un launcher dont le temps n'est pas lisible est ignoré sans erreur.
- **FR-033** : L'app DOIT être disponible en français et en anglais.
- **FR-034** : Le système PEUT récupérer sur Internet les jaquettes et les noms officiels des jeux. Les requêtes ne contiennent que ce qui identifie le jeu, jamais de temps de jeu ni d'identifiant de l'utilisateur.
- **FR-035** : Les métadonnées DOIVENT être mises en cache localement de façon agressive : une récupération par jeu, conservée sans limite de durée, sans rafraîchissement périodique ; un nouvel essai n'a lieu que si la récupération a échoué ou si l'utilisateur le demande.
- **FR-036** : L'utilisateur DOIT pouvoir couper tout accès réseau de l'app en un réglage ; l'app reste alors entièrement fonctionnelle.

### Hors périmètre

Exclu par choix de produit (pas seulement en v1) :
- Limites de temps, alertes, contrôle parental, objectifs, toute forme de restriction ou d'action.

Exclu de la v1 :
- Synchronisation entre plusieurs machines, compte en ligne.
- Fonctions sociales (partage, classements, amis).
- Succès/trophées des jeux.
- Cloud gaming dans un navigateur, jeux mobiles.

### Entités clés

- **Jeu** : un titre identifié de façon unique (nom affiché, nom officiel, jaquette éventuelle, sources connues), quels que soient le launcher et l'exécutable.
- **Programme** : un exécutable dans l'un de trois états : rattaché à un jeu, non reconnu (en attente de la décision de l'utilisateur, temps observé gardé à part), ou écarté (« pas un jeu »).
- **Métadonnées de jeu** : nom officiel et jaquette récupérés en ligne, gardés en cache local.
- **Session** : une période de jeu continue d'un jeu (début, fin, temps actif, temps lancé, origine de la détection).
- **Temps antérieur** : un temps total par jeu importé d'un launcher, sans détail de session.
- **Correction utilisateur** : une décision de l'utilisateur (pas un jeu, c'est un jeu, renommage, fusion) que le système applique à l'avenir.

## Critères de succès *(obligatoire)*

- **SC-001** : Sur un panel de 50 jeux populaires toutes sources confondues, au moins 95 % sont détectés et nommés correctement sans aucune action de l'utilisateur.
- **SC-002** : Sur une journée d'usage courant hors jeu (navigation, développement, vidéo), aucun faux positif.
- **SC-003** : L'écart entre la durée enregistrée et la durée réelle d'une session est inférieur à 1 minute.
- **SC-004** : Un nouvel utilisateur voit sa première session enregistrée sans avoir ouvert un seul réglage.
- **SC-005** : Le temps du jour et le jeu le plus joué de la semaine sont lisibles en moins de 3 secondes après l'ouverture de l'app.
- **SC-006** : Le service de suivi reste sous 1 % de CPU en moyenne et 50 Mo de RAM, sans baisse mesurable d'images par seconde en jeu.
- **SC-007** : Une correction (« pas un jeu », renommage) se fait en au plus 2 interactions depuis l'écran où l'erreur est visible.
- **SC-008** : En usage courant, l'app ne fait aucune requête réseau pour un jeu dont les métadonnées sont déjà en cache : au plus une récupération réussie par jeu sur toute la durée de vie de l'installation.

## Hypothèses

- Utilisateur cible : un joueur PC sur sa propre machine, qui veut savoir à quoi il joue, sans besoin d'administration.
- Windows 10+, macOS 13+ et Linux (X11 et Wayland) sont visés dès la v1.
- Risque connu : sous Wayland, savoir quelle fenêtre est au premier plan dépend du bureau utilisé, et la détection d'activité à la manette en arrière-plan varie selon l'OS. Le plan devra dire, OS par OS, ce qui est mesurable ; le repli est décrit dans les cas limites.
- Les sources de détection sont plutôt les bibliothèques des launchers installés, croisées avec l'observation des processus et une base de jeux connus ; les détails relèvent du plan.
- La v1 suit un seul utilisateur par compte OS ; pas de profils multiples dans l'app.
- L'app ne cherche pas à être un launcher : on ne lance pas de jeu depuis elle en v1.
