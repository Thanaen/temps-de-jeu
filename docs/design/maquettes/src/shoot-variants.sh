#!/bin/bash
# Capture les écrans des jeux de données extrêmes dans un dossier neuf par tour (SHOTS), pour ne jamais relire une vieille image :
# le pire cas aux trois largeurs, les autres à 1120 (et l'accueil à 820).
cd "$(dirname "$0")"; export SHOTS=${SHOTS:?donner SHOTS=shots-rN}
W="Accueil Accueil-4 Accueil-deplie Fiche-jeu Historique Historique-semaine Historique-annee Jeux-extrait Non-reconnus Programmes-ecartes Reglages"
for s in $W; do for w in 820 1120 1600; do ./shoot-variant.sh worst $s $w 1500 >/dev/null; done; done
./shoot-variant.sh worst Zone-notification 360 300 >/dev/null; ./shoot-variant.sh worst Accueil-clair 1120 1500 >/dev/null
for d in one lundi vide; do
  for s in Accueil Fiche-jeu Historique Historique-semaine Historique-annee Jeux Non-reconnus Programmes-ecartes Reglages; do
    [ "$d $s" = "vide Fiche-jeu" ] && continue # premier lancement : aucun jeu, donc aucune fiche
    ./shoot-variant.sh $d $s 1120 900 >/dev/null
  done
  ./shoot-variant.sh $d Accueil 820 660 >/dev/null; ./shoot-variant.sh $d Zone-notification 360 300 >/dev/null
done
ls ../out/variants/*/$SHOTS | wc -l
