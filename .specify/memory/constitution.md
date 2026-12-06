<!--
Sync Impact Report
- Version : (aucune) → 1.0.0 (première version publiée ; les brouillons précédents n'ont jamais été versionnés dans un dépôt)
- Principes : I à VIII (création initiale)
- Sections : Contraintes techniques, Flux de travail, Gouvernance
- Templates à vérifier : plan-template.md (Constitution Check) et tasks-template.md, à aligner après `specify init`
- TODO : aucun
-->

# Constitution de Temps de Jeu

## Principes fondamentaux

### I. Zéro configuration (NON NÉGOCIABLE)
Après l'installation, l'app suit le temps de jeu sans que l'utilisateur ait rien à régler : pas de dossier à indiquer, pas de jeu à ajouter, pas de compte à créer, pas de clé d'API à fournir, pas de droits administrateur à accorder. Tout réglage proposé est facultatif et a une valeur par défaut correcte. Une fonctionnalité qui exige une configuration pour fonctionner n'est pas acceptée telle quelle : elle doit être repensée.

Seule exception admise : un consentement que l'OS lui-même impose. Dans ce cas, l'app le demande une seule fois, en expliquant pourquoi, et continue de fonctionner au mieux s'il est refusé.

### II. Détection fiable et honnête
L'app ne compte dans les stats que ce qu'elle a reconnu comme un jeu. Un faux positif (compter un navigateur ou un IDE comme un jeu) est plus grave qu'un oubli, car il fausse les chiffres et casse la confiance. Un programme sur lequel l'app hésite n'est ni compté ni jeté : il est mis à part, et c'est l'utilisateur qui tranche. Quand l'app se trompe, l'utilisateur corrige en un geste et la correction est retenue.

L'app n'affiche jamais un chiffre qu'elle ne sait pas mesurer. Si un OS ou un environnement ne permet pas une mesure (par exemple savoir quelle fenêtre est au premier plan), elle se rabat sur une mesure moins fine et le dit.

Chaque source de détection est vérifiée par des tests construits à partir de cas réels.

### III. Local et privé par défaut
Les données de jeu restent sur la machine. Aucune télémétrie, aucun compte.

Pour reconnaître les jeux, l'app doit regarder quels programmes tournent. Elle n'en garde que le strict nécessaire : rien sur les programmes écartés comme n'étant pas des jeux, jamais le contenu des fenêtres, jamais ce qui est tapé au clavier. De l'activité de l'utilisateur, elle ne retient qu'une chose : actif ou inactif.

La détection fonctionne sans réseau, et la liste des programmes qui tournent ne quitte jamais la machine. Le réseau n'est admis que pour deux usages : récupérer les jaquettes et noms officiels des jeux reconnus, et vérifier s'il existe une mise à jour. Ces requêtes ne contiennent que ce qui est nécessaire pour identifier le jeu demandé, jamais de temps de jeu ni d'identifiant de l'utilisateur. Ce qui est récupéré est mis en cache de façon agressive pour réduire les échanges au strict minimum. L'utilisateur peut couper tout accès réseau, et l'app reste alors pleinement utilisable.

### IV. Passif, discret et sobre
L'app observe les jeux de l'extérieur, par les interfaces publiques de l'OS. Elle n'injecte rien dans un jeu, ne lit pas sa mémoire, n'affiche rien par-dessus et n'installe ni pilote ni service à privilèges. Un jeu, et son système anti-triche, ne doivent voir aucune différence entre une machine avec l'app et une machine sans.

Le suivi ne doit jamais faire baisser les performances d'un jeu. Il tourne même fenêtre fermée, sans garder l'interface en mémoire. Budget cible du suivi en arrière-plan : moins de 1 % d'un cœur de CPU en moyenne et moins de 50 Mo de RAM. Ces budgets sont mesurés avant chaque version, pas supposés.

Aucune notification système par défaut. Toute notification est un choix explicite de l'utilisateur.

### V. Natif et vraiment multi-OS
Windows, macOS et Linux sont des plateformes de premier rang : une fonctionnalité n'est terminée que quand elle marche sur les trois, ou que l'écart est documenté et justifié dans la spec. L'interface est native, sans webview.

### VI. Simplicité de l'expérience
Moins d'écrans, mieux finis. L'information la plus utile (« combien j'ai joué, à quoi ») se lit en un coup d'œil dès l'ouverture. Chaque nouvel écran, chaque nouveau réglage doit justifier sa présence : dans le doute, on ne l'ajoute pas.

### VII. Les données de l'utilisateur sont sacrées
L'historique enregistré survit à un crash, à une coupure de courant et à une mise à jour ; seule la dernière minute d'une session en cours peut être perdue. Une migration de données n'est jamais destructive et elle est testée sur des données réelles avant d'être livrée. L'utilisateur peut exporter tout son historique dans un format ouvert, et supprimer ce qu'il veut.

### VIII. Observer, jamais restreindre
L'app est un outil de mesure de soi : elle constate et analyse. Elle ne limite pas, ne bloque pas, n'alerte pas et n'agit jamais sur les jeux ni sur l'utilisateur. Elle présente les chiffres sans jugement de valeur. Limites de temps, objectifs et contrôle parental sont hors du produit.

## Contraintes techniques

- Langage : Rust stable. Interface : GPUI. Les éléments que GPUI ne fournit pas (icône de zone de notification, par exemple) passent par les interfaces natives de l'OS, jamais par une webview.
- Stockage local embarqué, sans serveur.
- Le cœur de détection et de comptage est indépendant de l'interface : il se teste sans fenêtre et tourne sans elle.
- Le code spécifique à chaque OS est isolé derrière une interface commune.
- Le projet est développé en public, dans un dépôt ouvert.

## Flux de travail

- Le développement suit spec-kit : constitution → `/speckit.specify` → `/speckit.clarify` → `/speckit.plan` → `/speckit.tasks` → `/speckit.implement`.
- Le plan de chaque fonctionnalité passe une vérification de conformité à cette constitution ; tout écart est justifié dans la section « Complexity Tracking ».
- La logique de détection et de calcul du temps est couverte par des tests automatisés avant d'être fusionnée.
- L'intégration continue compile et teste sur Windows, macOS et Linux.

## Gouvernance

Cette constitution prime sur les autres pratiques du projet. Toute modification passe par une mise à jour de ce fichier avec incrément de version (MAJEUR : principe retiré ou redéfini ; MINEUR : principe ou section ajouté ; CORRECTIF : clarification) et un rapport d'impact en tête de fichier. Chaque revue de code vérifie la conformité aux principes.

**Version** : 1.0.0 | **Ratifiée** : 2026-12-05 | **Dernière modification** : 2026-12-05
