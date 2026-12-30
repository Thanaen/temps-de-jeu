# Recherche : amis de jeu

## R1. D'où vient l'information

**Choix** : `ISteamFriends::GetFriendGamePlayed`, demandée au client Steam qui tourne. Elle donne pour chaque ami, et pour soi, le jeu, le salon et le serveur.

Écarté :

| Piste | Raison |
| --- | --- |
| `config/coplay_<id>.vdf` | Une seule entrée par personne, 100 au plus ; rien depuis le 19/07/2026 malgré des dizaines de jours de parties entre amis |
| `logs/console_log.txt` | Seulement les fois où l'on rejoint un ami, pas la partie |
| Rich Presence | Vide pour un programme qui n'annonce pas de jeu, même après l'avoir demandée |
| API Web de Steam | Demande une clé (principe I) |
| GOG, Epic, EA, Ubisoft, Battle.net, Xbox, Riot, Discord | Rien d'exploitable trouvé, ou compte et accord de l'éditeur nécessaires ; Epic, EA, Ubisoft et Battle.net n'ont pas été essayés sur une machine où ils sont installés |

## R2. Ce que les essais ont montré

- **BOMBANANA**, 26/12/2026, 23 h 19 à 0 h 41, un relevé toutes les 15 s : même salon que deux amis du début à la fin, amis sur d'autres jeux jamais confondus, aucun échec. Le salon disparaît une quinzaine de secondes avant le jeu : lire en fin de partie serait trop tard.
- **WARDOGS** : 40 adresses `steam://joinlobby` en trois mois, donc le jeu a un salon Steam. Un même salon a été rejoint à plus de 1 h 20 d'écart. Le 28/12/2026, de 22 h 13 à 0 h 58, avec un ami dans la partie : Steam a dit où était l'utilisateur pendant toute la session, avant même que l'ami arrive, mais jamais au même endroit que lui. L'ami a été relevé comme possible 10 minutes, puis absent des relevés pendant deux heures ; un relevé ne disait pas pourquoi. Même suite de relevés avec un autre ami les 27 et 28/12. Le plus probable est que chaque joueur, ou chaque escouade, garde son salon. Deux salons différents ne prouvent donc pas deux parties : sans deux serveurs à comparer, l'ami est possible. Et `placed_ms` ne suffit pas à dire qu'un jeu est couvert. À confirmer à la prochaine partie : son temps possible doit suivre celui de la session.

## R3. Un processus à part, une fois par minute

`steamclient64.dll` n'est pas chargée dans l'agent. Elle y resterait, prendrait une quinzaine de Mio, gênerait la mise à jour de Steam, et un plantage couperait le suivi. L'agent relance donc son exécutable avec `--steam-friends`, qui fait un relevé et finit. Il est arrêté au bout de 10 s.

Coût d'un relevé, build optimisé, 20 essais sous Windows, Steam ouvert et sans jeu lancé : 61 ms en médiane (335 ms la première fois), 31 ms de processeur, 22,5 Mio au plus pendant ce temps. À un par minute, 0,05 % d'un cœur. Lire 29 amis ajoute environ 1 ms (mesuré à part, en Python). L'agent, lui, ne charge rien.

La DLL est celle que Steam déclare au registre. Ses interfaces se demandent par nom et version (`SteamClient021`, `SteamFriends017`), ce qui fixe l'ordre de leurs méthodes ; une version retirée rend NULL et le relevé est vide. `steam_api64.dll` n'est pas redistribuée.

## R4. Quel temps donner à un ami

**Choix** : le temps actif de la session entre deux relevés. Le temps écoulé aurait donné à un ami deux heures sur une session qui en affiche quarante minutes, quand le jeu reste ouvert derrière autre chose.

Seul le temps acquis compte. Le suivi garde en attente les minutes sans action, puis les confirme au retour de l'utilisateur ou les retire au bout de cinq minutes. Confirmées d'un coup, elles peuvent dater d'avant le relevé précédent, quand l'ami n'était pas encore là : un relevé ne donne donc jamais plus que le temps écoulé depuis le précédent, et le reste ne va à personne. Un ami peut avoir moins de temps que la session, jamais plus : une pause à cheval sur deux relevés en perd un peu, une longue cinématique bien plus. `placed_ms` suit la même règle.

## R5. Risques

- **Conditions de Steam** : cet accès sans identifiant de jeu n'est pas documenté. L'accord de souscription restreint l'automatisation et la modification du client. Le relevé ne fait que lire, mais un risque pour le compte ne peut pas être exclu. L'essai se limite au compte du mainteneur, qui l'a accepté.
- **Anti-triche** : le jeu n'est ni ouvert ni lu, et le processus ne parle qu'à Steam.
- **Rupture** : une mise à jour de Steam peut retirer une version d'interface. On perd les relevés, pas le suivi.
