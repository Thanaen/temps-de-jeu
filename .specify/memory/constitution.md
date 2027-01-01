<!--
Sync Impact Report
- Version : 1.0.1 → 1.1.0 (contrainte technique remplacée)
- Principes : aucun changement
- Sections : Contraintes techniques (Blood et Blood UI remplacent Rust et GPUI ; `menubar` pour la zone de notification ; C seulement aux frontières avec l'OS)
- Templates : aucun à modifier
- Documents alignés : AGENTS.md, README.md, DESIGN.md, docs/, plan.md, research.md, contracts/
- TODO : mesurer le budget du principe IV sur une heure de jeu avant la prochaine version (docs/perf/README.md)
-->

# Constitution de Temps de Jeu

Ce document pose les principes. Les chiffres (délais, budgets, seuils) et le détail des fonctionnalités vivent dans les specs, qui doivent respecter ces principes.

## Principes fondamentaux

### I. Zéro configuration (NON NÉGOCIABLE)
Une fois l'app lancée pour la première fois, elle suit le temps de jeu sans que l'utilisateur ait rien à régler : pas de dossier à indiquer, pas de jeu à ajouter, pas de compte à créer, pas de clé d'API à fournir, pas de droits administrateur pour fonctionner. Tout réglage proposé est facultatif et a une valeur par défaut correcte. Une fonctionnalité qui exige une configuration pour fonctionner n'est pas acceptée telle quelle : elle doit être repensée.

Seule exception admise : un consentement que l'OS lui-même impose. Dans ce cas, l'app le demande une seule fois, en expliquant pourquoi, et continue de fonctionner au mieux s'il est refusé.

### II. Détection fiable et honnête
L'app ne compte dans les stats que ce qu'elle a reconnu comme un jeu. Compter à tort un navigateur ou un IDE est plus grave qu'oublier un jeu, car cela fausse les chiffres et casse la confiance. Un programme sur lequel l'app hésite n'est ni compté ni jeté : il est mis à part, et c'est l'utilisateur qui tranche. Quand l'app se trompe, l'utilisateur corrige en un ou deux gestes, sans passer par les réglages ; la correction est retenue et il peut revenir dessus.

L'app n'affiche jamais un chiffre qu'elle ne sait pas mesurer. Si un OS ou un environnement ne permet pas une mesure, elle se rabat sur une mesure moins fine et le dit.

### III. Local et privé par défaut
Les données de jeu restent sur la machine. Aucune télémétrie, aucun compte.

Pour reconnaître les jeux, l'app doit regarder quels programmes tournent. Elle n'en garde que le strict nécessaire : rien sur les programmes que la détection écarte d'elle-même, jamais le contenu des fenêtres, jamais ce qui est tapé au clavier. De l'activité de l'utilisateur, elle ne retient qu'une chose : actif ou inactif. D'un programme que l'utilisateur a lui-même écarté, elle ne garde que le nom, pour ne plus le proposer, dans une liste qu'il peut corriger.

Le suivi ne dépend jamais du réseau, et la liste des programmes qui tournent ne quitte jamais la machine. Le réseau ne sert qu'à des usages accessoires, que la spec énumère un par un. Aucun de ces usages ne transmet de données d'usage ni d'identifiant de l'utilisateur, tous réduisent leurs échanges au strict minimum, et l'utilisateur peut couper tout accès réseau sans rien perdre du suivi.

### IV. Passif, discret et sobre
L'app observe les jeux de l'extérieur, par les interfaces publiques de l'OS, comme le ferait un gestionnaire de tâches. Elle n'injecte rien dans un jeu, ne lit pas sa mémoire, n'affiche rien par-dessus et n'installe ni pilote ni service à privilèges. Elle ne doit donner à aucun système anti-triche de raison de s'intéresser à elle.

Le suivi ne doit jamais faire baisser les performances d'un jeu. Il tourne fenêtre fermée, sans garder l'interface en mémoire. Chaque spec fixe un budget chiffré de CPU et de mémoire pour le suivi en arrière-plan ; ce budget est mesuré avant chaque version, pas supposé.

L'app n'envoie aucune notification de sa propre initiative.

### V. Natif et vraiment multi-OS
Windows, macOS et Linux sont des plateformes de premier rang : une fonctionnalité n'est terminée que quand elle marche sur les trois, ou que l'écart est documenté et justifié dans la spec ou dans le plan. L'interface est native, sans webview.

### VI. Simplicité de l'expérience
Moins d'écrans, mieux finis. L'information la plus utile (« combien j'ai joué, à quoi ») se lit en un coup d'œil dès l'ouverture. Chaque nouvel écran, chaque nouveau réglage doit justifier sa présence : dans le doute, on ne l'ajoute pas.

### VII. Les données de l'utilisateur sont sacrées
L'historique enregistré survit à un crash, à une coupure de courant et à une mise à jour ; seule une perte minime et bornée de la session en cours est tolérée, et la spec fixe cette borne. Une migration de données n'est jamais destructive et elle est testée sur des données réelles avant d'être livrée. L'utilisateur peut exporter tout son historique dans un format ouvert, et effacer ce qu'il veut. Aucune session de jeu n'est effacée sans que l'utilisateur l'ait décidé ; il peut annuler juste après, ou bien l'effacement lui a demandé une confirmation explicite.

### VIII. Observer, jamais restreindre
L'app est un outil de mesure de soi : elle constate et analyse. Elle ne limite pas, ne bloque pas, n'alerte pas et n'agit jamais sur les jeux ni sur l'utilisateur. Elle présente les chiffres sans jugement de valeur. Limites de temps, objectifs et contrôle parental sont hors du produit.

## Contraintes techniques

- Langage : Blood, à la version que fixe `workspace.blood`. Interface : Blood UI, sans webview.
- Ce que Blood fournit passe avant une bibliothèque tierce. La zone de notification vient du paquet `menubar` tant que la bibliothèque standard n'en a pas.
- Le C ne sert qu'aux frontières avec l'OS, quand Blood ne peut pas appeler une interface directement.
- Stockage local embarqué, sans serveur.
- Le cœur de détection et de comptage est indépendant de l'interface : il se teste sans fenêtre et tourne sans elle.
- Le code spécifique à chaque OS est isolé derrière une interface commune.
- Le projet est développé en public, dans un dépôt ouvert.

## Flux de travail

- Une nouvelle fonctionnalité suit spec-kit : constitution → `/speckit-specify` → `/speckit-clarify` → `/speckit-plan` → `/speckit-tasks` → `/speckit-implement`. Une correction, une optimisation ou un remaniement passe par une issue et une PR, sans nouvelle spec.
- Le plan de chaque fonctionnalité passe une vérification de conformité à cette constitution ; tout écart est justifié dans la section « Complexity Tracking » du plan.
- La détection et le calcul du temps sont couverts par des tests automatisés avant d'être fusionnés. Chaque source de détection est vérifiée par des tests construits à partir de cas réels.
- L'intégration continue compile et teste sur Windows, macOS et Linux.

## Gouvernance

Cette constitution prime sur les autres pratiques du projet. Toute modification passe par une mise à jour de ce fichier avec incrément de version (MAJEUR : principe retiré ou redéfini ; MINEUR : principe ou section ajouté ; CORRECTIF : clarification) et un rapport d'impact en tête de fichier. Chaque revue de code vérifie la conformité aux principes.

**Version** : 1.1.0 | **Ratifiée** : 2026-12-05 | **Dernière modification** : 2026-12-31
