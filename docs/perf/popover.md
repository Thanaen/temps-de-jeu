# Délai d'apparition du popover

Passage performance du 2026-12-19 (#155). Secteur : le temps entre le clic sur l'icône de la zone de notification et le popover à l'écran. Budget : 300 ms (`SLOW`, research.md R2). Au-delà, deux fois de suite, l'agent montre le menu natif à la place pendant une heure.

Le popover est un nouveau processus à chaque ouverture (`temps-de-jeu --popover`). L'agent mesure son délai du lancement à la ligne `shown`, que le popover écrit à sa première image.

## Banc

`scripts/bench-popover.sh <binaire> <base>|vide repos|jeu [ouvertures] [séries]` lance un agent sous Xvfb dans un dossier de données neuf. Puis il ouvre et ferme le popover comme l'agent le fait au clic : l'entrée standard reste ouverte, puis il la ferme. Il chronomètre le même délai que l'agent, du lancement à `shown`. Chaque série fait 10 ouvertures par défaut, et il y a 3 séries. Le banc rend à part la première ouverture de chaque série, puis la médiane, le minimum et le maximum des suivantes.

- **base** : l'historique synthétique de 5 ans de `bench-stats` (voir [agregats.md](agregats.md)), décalé pour finir aujourd'hui, ou une base vide.
- **repos** : aucune partie en cours. **jeu** : un jeu Steam factice tourne, et le popover prend la hauteur du panneau en jeu (`--playing`).

Conditions : conteneur Linux, 4 cœurs Xeon à 2,1 GHz, build release, sans autre charge. Sous Xvfb, le rendu est logiciel (llvmpipe, Vulkan `lvp`). Le popover ne sert que sous Windows et macOS (sous Linux, le clic montre le menu natif). Ces mesures sont donc un indicateur : elles situent la part de l'app, pas le délai réel sur ces systèmes.

## Résultats

| Base | Cas | Première ouverture d'une série | Ouvertures suivantes (médiane, min – max) | Au-delà de 300 ms |
| --- | --- | --- | --- | --- |
| 5 ans | repos | 251, 306, 309 ms | 228 ms (183 – 265) | 0 sur 27 |
| 5 ans | repos (2e passe) | 235, 234, 241 ms | 205 ms (179 – 259) | 0 sur 27 |
| 5 ans | jeu | 265, 231, 228 ms | 195 ms (185 – 214) | 0 sur 27 |
| vide | repos | 244, 222, 224 ms | 192 ms (167 – 205) | 0 sur 27 |

- Les ouvertures suivantes tiennent le seuil avec 35 à 100 ms de marge. Deux passes du même cas diffèrent de 10 % : c'est le bruit du banc.
- La première ouverture d'une série coûte 20 à 80 ms de plus. Chaque série part d'un dossier personnel neuf, donc d'un cache de shaders de Mesa vide (`~/.cache/mesa_shader_cache`) : le rendu logiciel compile alors ses pipelines. Deux fois sur 12, elle dépasse les 300 ms. Une seule ouverture ne fait pas basculer sur le menu natif : il en faut deux de suite.
- La taille de l'historique et la partie en cours ne changent presque rien.
- Une ouverture isolée a pris 4,9 s, juste après une compilation release qui avait écrit plusieurs Go. Elle ne s'est pas reproduite dans les 15 séries suivantes, ni avec un exécutable copié sans passer par le cache disque.

## Ce qui limite

Une trace `strace -f -tt` d'une ouverture (qui ralentit tout d'un facteur 3) donne l'ordre des étapes :

| Étape | Début | Fin |
| --- | --- | --- |
| connexion à l'agent | 15 ms | 15 ms |
| fontconfig | 15 ms | 47 ms |
| connexion X11 | 96 ms | 303 ms |
| lecture de la base (3 fichiers ouverts) | 124 ms | 126 ms |
| Vulkan (pilotes) | 136 ms | 218 ms |
| cache de shaders de Mesa | 267 ms | 458 ms |
| polices Inter ouvertes 101 fois | 77 ms | 602 ms |
| `shown` | | 608 ms |

La part de l'app (connexion à l'agent, lecture de la base, état du popover) tient en quelques millisecondes. Le reste est le démarrage de GPUI :

- l'initialisation du rendu Vulkan et la compilation des pipelines en logiciel, propres à ce banc ;
- la lecture des polices par cosmic-text : il rouvre chaque fichier de police pour chaque combinaison famille et graisse, et ce coût est propre à Linux.

Inter n'est pas une police de l'app (elle embarque Instrument Sans et Azeret Mono) : c'est une police du système de ce conteneur, en de nombreuses graisses. Ce coût dépend donc des polices installées sur la machine.

Sous Windows (DirectX, DirectWrite) et macOS (Metal, Core Text), ces deux étapes passent par d'autres chemins.

## Décision

Aucun changement de code ne peut atteindre le gain de 20 % que demande la méthode ([README](README.md)) côté app : sa part est de quelques millisecondes sur environ 200. Le seuil de 300 ms est tenu sous Linux en rendu logiciel. Le délai réel reste à mesurer sur Windows et macOS, sur matériel.

Pour s'en approcher, l'agent note désormais chaque ouverture au-delà du seuil (« popover à l'écran en … ms ») et chaque popover fermé avant d'être venu à l'écran. Ce sont les deux cas qui font basculer sur le menu natif. Ces lignes vont sur la sortie d'erreur, invisible dans un build Windows, et dans le journal du build perso du mainteneur ([docs/perso.md](../perso.md)) : c'est de là que viendront les premiers délais sur matériel. Les ouvertures sous le seuil ne sont pas notées.
