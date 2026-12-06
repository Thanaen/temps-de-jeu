#!/bin/bash
# usage: [SHOTS=dossier] shoot-variant.sh <dataset> <screen> <width> <height>  → out/variants/<dataset>/<dossier>/<screen>-<width>.png
S=${SHOTS:-shots}
cd "$(dirname "$0")/../out/variants/$1" && mkdir -p "$S"
google-chrome --headless=new --no-sandbox --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
  --window-size=$3,$4 --virtual-time-budget=1500 --screenshot="$S/$2-$3.png" "file://$PWD/$2.html" >/dev/null 2>&1
echo "$1/$S/$2-$3.png"
