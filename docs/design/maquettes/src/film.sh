#!/bin/bash
# Images clés des animations : fige la démonstration à 0, 25, 50 et 100 % de chaque transition, puis assemble des bandes.
# usage: film.sh   → out/motion/film-*.png
cd "$(dirname "$0")/../out" && mkdir -p motion
shot() { # nom, requête
  google-chrome --headless=new --no-sandbox --disable-gpu --hide-scrollbars --force-device-scale-factor=1.5 \
    --window-size=1120,900 --virtual-time-budget=400 --screenshot="motion/$1.png" "file://$PWD/preview/A-Mouvement-demo.html?$2" >/dev/null 2>&1
}
# Zones des cartes lues dans la page (ordre du document : 1 et 2, 5, 3, 4), converties à l'échelle 1,5.
CARDS=$(google-chrome --headless=new --no-sandbox --disable-gpu --window-size=1120,840 --virtual-time-budget=400 --dump-dom "file://$PWD/preview/A-Mouvement-demo.html" 2>/dev/null | grep -o 'data-cards="[^"]*"' | cut -d'"' -f2)
zone() { echo "$CARDS" | cut -d';' -f$1 | awk -F, '{printf "%dx%d+%d+%d", $3*1.5, $4*1.5, $1*1.5, $2*1.5}'; }
C1=$(zone 1); C5=$(zone 2); C3=$(zone 3); C4=$(zone 4)
strip() { # nom, zone, préfixe requête, durée, fractions...
  local name=$1 crop=$2 q=$3 span=$4; shift 4; local files=()
  for at in "$@"; do
    shot "$name-$at" "$q&span=$span&at=$at"
    convert "motion/$name-$at.png" -crop "$crop" +repage "motion/c-$name-$at.png"
    files+=(-label "$name · $(awk "BEGIN{printf \"%d\", $at*$span}") ms" "motion/c-$name-$at.png")
  done
  montage "${files[@]}" -tile "$#x1" -geometry +6+6 -background '#2a2f35' -fill '#e6e9ec' -pointsize 22 "motion/bande-$name.png"
}
strip retrait $C1 "state=removed" 200 0 0.25 0.5 1
strip annulation $C1 "pre=removed&state=undo" 200 0 0.25 0.5 1
strip reduit-retrait $C1 "pre=reduce&state=removed" 200 0.5
strip deuxieme-retrait $C1 "pre=removed&state=d3" 200 0 0.5 1
strip derniere-ligne $C1 "pre=d1,d2&state=d3" 200 0.5 1
strip jaquette $C3 "pre=nocover&state=cover" 200 0 0.25 0.5 1
strip bascule $C4 "state=off" 120 0 0.25 0.5 1
strip point $C5 "state=pulse" 2000 0 0.25 0.5
convert motion/bande-retrait.png motion/bande-annulation.png -append motion/film-ligne.png
convert motion/bande-deuxieme-retrait.png motion/bande-derniere-ligne.png -append motion/film-plusieurs.png
convert motion/bande-jaquette.png motion/bande-bascule.png motion/bande-point.png -append motion/film-petits.png
ls motion/film-*.png motion/bande-reduit-retrait.png
