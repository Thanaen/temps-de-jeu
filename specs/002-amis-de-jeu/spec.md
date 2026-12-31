# Spécification fonctionnelle : Amis de jeu

**Fonctionnalité** : `002-amis-de-jeu`
**Créée** : 2026-12-27
**Statut** : clarifiée le 2026-12-27 ; en essai dans le build perso
**Entrée** : demande du mainteneur, « avoir la data en local des amis avec qui on aurait pu jouer à des jeux », sans aucune saisie manuelle, et intégrée proprement dans l'app.

## Clarifications

### Session 2026-12-27

Tranchées sans question : le mainteneur a demandé une conception autonome.

- Q : « Avec qui on aurait pu jouer », est-ce tout ami en ligne ? → R : Non. Un ami compte s'il est sur le même jeu en même temps que moi. Un ami en ligne sur autre chose n'apprend rien et ne laisse aucune trace.
- Q : Et quand on ne sait pas s'il était dans ma partie ? → R : On le retient comme possible, séparé du certain, dans les données comme à l'écran.
- Q : Où le montrer ? → R : Sur la session et sur la fiche du jeu, là où l'on cherche déjà « quand j'ai joué ». Pas d'écran « Amis ».
- Q : Quel temps compter avec un ami ? → R : Le temps actif, comme partout ailleurs. Un ami n'a jamais plus de temps que la session.
- Q : Et sur la session, l'ami possible ? → R : D'abord tu ; nommé depuis le 31/12/2026, quand il était sur le jeu pendant au moins la moitié du temps actif, et sans dire « avec ». Bien des jeux ne disent jamais où sont leurs joueurs : tu, une soirée à deux se lisait comme jouée seul ([research.md](research.md), R2).
- Q : Un réglage ? → R : Pas pendant l'essai. Il est obligatoire avant une version publique.
- Q : Que faire des amis dans la copie quotidienne du build perso ? → R : Garder les temps, qui servent à juger l'essai, et remplacer chaque nom et identifiant par un numéro. L'identité d'autres personnes n'a pas à partir.

## Scénarios utilisateur et tests *(obligatoire)*

### User Story 1 : Mes parties entre amis se notent seules (Priorité : P1)

Je joue à un jeu Steam avec des amis. L'app retient lesquels, et combien de temps, sans que je fasse rien.

**Pourquoi cette priorité** : sans donnée, rien à montrer. Et une soirée non notée est perdue : rien ne permet de la retrouver après coup.

**Test indépendant** : jouer 10 minutes avec un ami dans la même partie, fermer le jeu, exporter et retrouver l'ami sur la session.

**Scénarios d'acceptation** :

1. **Étant donné** un ami dans ma partie, **quand** elle dure, **alors** le temps passé ensemble s'ajoute à la session.
2. **Étant donné** un ami sur le même jeu sur un autre serveur que le mien et hors de mon salon, **alors** il n'est pas noté.
3. **Étant donné** un ami en ligne sur un autre jeu ou sur aucun, **alors** il n'est pas noté.
4. **Étant donné** un jeu qui ne dit pas dans quelle partie sont les joueurs, ou qui les montre dans deux salons différents sans donner les deux serveurs, **quand** un ami y joue en même temps que moi, **alors** il est noté comme possible.
5. **Étant donné** Steam fermé ou qui ne répond pas, **quand** je joue, **alors** le suivi du temps continue comme avant.

### User Story 2 : Je retrouve avec qui j'ai joué (Priorité : P1)

J'ouvre un jeu ou un jour passé, et je lis avec qui j'y étais.

**Pourquoi cette priorité** : c'est l'usage de la donnée. Avec la story 1, elle forme le produit minimal.

**Test indépendant** : avec un historique connu, vérifier les noms et les temps sur la fiche et dans l'Historique.

**Scénarios d'acceptation** :

1. **Étant donné** une session jouée avec Ada et Noé, **quand** j'ouvre la fiche du jeu ou ce jour dans l'Historique, **alors** leurs noms suivent les heures de la session.
2. **Étant donné** un jeu où des amis ont été vus, **quand** j'ouvre sa fiche, **alors** un bloc « Amis » donne pour chacun le nombre de sessions et le temps, du plus long au plus court.
3. **Étant donné** un ami seulement possible, **alors** le bloc « Amis » le dit. S'il était sur le jeu pendant au moins la moitié du temps actif d'une session où aucun ami n'est certain, elle le nomme « aussi en jeu », jamais « avec ».
4. **Étant donné** un jeu ou une session sans ami vu, **alors** rien ne s'ajoute à l'écran, et rien ne dit que j'étais seul.
5. **Étant donné** plus de noms que la ligne n'en peut montrer, **alors** ils se coupent, ou sont comptés au-delà de trois ; les heures et la durée restent entières, et le survol donne tous les noms.

### User Story 3 : Ces données restent à moi (Priorité : P1)

**Pourquoi cette priorité** : ces données parlent d'autres personnes. Elles suivent les mêmes règles que les sessions, et une de plus : elles ne partent jamais seules.

**Test indépendant** : supprimer, annuler, exporter et tout effacer, puis relire la base.

**Scénarios d'acceptation** :

1. **Quand** je supprime une session, **alors** ses amis partent avec elle, et reviennent si j'annule.
2. **Quand** plus aucune session ne cite un ami, **alors** son nom disparaît de la base.
3. **Quand** je choisis « Tout effacer », **alors** il ne reste aucun ami.
4. **Quand** j'exporte, **alors** les amis de chaque session y sont, le certain séparé du possible.
5. **Quand** le build perso envoie sa copie quotidienne de la base, **alors** elle donne les temps passés avec « ami 1 », « ami 2 », sans aucun nom ni identifiant Steam.

### Cas limites

- Ami invisible, hors ligne ou qui cache son jeu : Steam ne le montre pas, il n'est pas noté (FR-004).
- Veille ou longue panne de Steam : le temps écoulé n'est attribué à personne (FR-009).
- Jeu relancé en moins de 2 minutes : les deux sessions n'en font qu'une, leurs amis s'additionnent (FR-007).
- Jeu laissé ouvert sans y toucher : ce temps ne compte pas plus avec un ami que pour la session (FR-002).
- Rencontre de moins de deux minutes : elle peut manquer (FR-009).
- Pseudo changé : le dernier vu remplace l'ancien partout, passé compris.
- Deux amis au même pseudo : ils restent deux lignes.
- Ami dans ma partie pendant une moitié de la session, puis dans une autre : seule la première moitié compte comme ensemble (FR-002).
- Jeux fusionnés ou séparés : les amis suivent les sessions (FR-007).

## Exigences *(obligatoire)*

### Exigences fonctionnelles

- **FR-001** : Pendant une session d'un jeu lancé par Steam, le système DOIT relever les amis Steam présents sur le même jeu, sans réglage ni saisie.
- **FR-002** : Un ami NE DOIT être noté « ensemble » que pour le temps de jeu actif où Steam le place dans la même partie que l'utilisateur : même salon, ou même serveur.
- **FR-003** : Un ami sur le même jeu dont la partie n'est pas connue DOIT être distingué du précédent, dans les données et à l'écran.
- **FR-004** : L'absence d'ami vu NE DOIT PAS être présentée comme une partie jouée seul.
- **FR-005** : Un relevé NE DOIT ni bloquer ni arrêter le suivi du temps, ni ouvrir ou lire le jeu.
- **FR-006** : Un ami qui n'est pas sur le jeu en cours NE DOIT laisser aucune trace, journal compris.
- **FR-007** : Les amis DOIVENT suivre leurs sessions : suppression, annulation, relance, fusion et séparation de jeux, « Tout effacer », export.
- **FR-008** : Le nom et l'identifiant d'un ami NE DOIVENT quitter la machine que par un export demandé par l'utilisateur.
- **FR-009** : Le temps entre deux relevés NE DOIT être attribué que si les deux sont assez proches (150 s au plus) ; sinon il n'est attribué à personne.
- **FR-010** : La fiche d'un jeu DOIT donner, pour chaque ami, le nombre de sessions et le temps ; la fiche et l'Historique DOIVENT nommer les amis certains de chaque session ou, sans ami certain, ceux qui étaient sur le jeu pendant au moins la moitié de son temps actif, en disant la différence ; au-delà de trois, les compter.
- **FR-011** : Le système DOIT retenir si Steam a dit où était l'utilisateur, pour savoir quels jeux sont couverts.
- **FR-012** : Pendant l'essai, le relevé NE DOIT exister que dans le build perso sous Windows. Ailleurs, rien ne change pour l'utilisateur.

### Hors périmètre

- Les autres launchers : aucun ne donne cette information sur la machine sans compte ni accord de l'éditeur ([research.md](research.md), R1).
- Les joueurs qui ne sont pas des amis.
- Les parties d'avant l'installation.
- Un écran « Amis » tous jeux confondus, des avatars, des liens vers les profils.

### Entités clés

- **Ami** : une personne de la liste d'amis d'un launcher, vue au moins une fois sur le même jeu en même temps que l'utilisateur. Un identifiant stable et le dernier nom vu.
- **Présence** : un ami sur une session, avec le temps certain et le temps possible.

## Critères de succès *(obligatoire)*

- **SC-001** : Sur deux semaines de jeu, 95 % des sessions d'au moins 5 minutes jouées avec un ami, dans un jeu qui dit où sont ses joueurs, portent le bon ami.
- **SC-002** : Aucun ami noté « ensemble » à tort sur ces deux semaines.
- **SC-003** : Avec le relevé, le suivi reste dans les budgets de processeur et de mémoire de la v1.
- **SC-004** : Depuis l'accueil, retrouver avec qui l'on a joué à un jeu donné demande deux clics au plus.

## Hypothèses

- Steam tourne et l'utilisateur y est connecté : c'est le cas quand un jeu Steam est lancé.
- Une part des jeux ne dit pas où sont ses joueurs. Un seul a été observé de bout en bout ; l'essai sert à mesurer cette part (FR-011).
- Un jeu Steam que l'utilisateur a confirmé lui-même, avant que l'app le reconnaisse, n'est pas rattaché à Steam : il n'a pas de relevé.
- L'accès à Steam n'est pas documenté et peut cesser avec une mise à jour. On perd alors les relevés, pas le suivi.

## Avant une version publique

1. Un essai concluant sur SC-001 et SC-002.
2. Une décision sur les conditions d'utilisation de Steam ([research.md](research.md), R5), et une modification des principes III et IV de la constitution.
3. Un réglage pour couper le relevé, et un geste pour oublier un ami.
4. Linux et macOS, ou un écart justifié (principe V).
