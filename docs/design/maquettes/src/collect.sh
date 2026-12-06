#!/bin/bash
# usage: collect.sh <N>  → rassemble dans review/r<N>/ les captures du tour : planches, données extrêmes (rognées par le bas seulement), images clés.
N=${1:?numéro du tour}; R="$(cd "$(dirname "$0")/.." && pwd)/review/r$N"; OUT="$(cd "$(dirname "$0")/../out" && pwd)"
mkdir -p "$R/ecrans" "$R/extremes" "$R/mouvement"
for f in "$OUT"/shots-r$N/*.png; do b=$(basename "$f"); case $b in B-*|C-*) ;; E-*) cp "$f" "$R/extremes/$b";; A-Mouvement-demo.png) cp "$f" "$R/mouvement/$b";; *) cp "$f" "$R/ecrans/$b";; esac; done
bottom() { # garde toute la largeur et le haut, coupe seulement le vide du bas
  local box; box=$(convert "$1" -format "%@" info:); local h=${box#*x}; h=${h%%+*}; local y=${box##*+}; local w; w=$(identify -format "%w" "$1")
  convert "$1" -crop "${w}x$((y + h + 24))+0+0" +repage "$2"
}
for p in pire:worst un:one lundi:lundi vide:vide; do for f in "$OUT"/variants/${p#*:}/shots-r$N/*.png; do bottom "$f" "$R/extremes/${p%%:*}-$(basename "$f")"; done; done
cp "$OUT"/motion/film-*.png "$OUT"/motion/bande-reduit-retrait.png "$R/mouvement/"
echo "$(ls "$R/ecrans" | wc -l) écrans, $(ls "$R/extremes" | wc -l) extrêmes, $(ls "$R/mouvement" | wc -l) mouvement"
