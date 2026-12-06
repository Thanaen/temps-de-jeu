#!/bin/bash
# usage: shoot.sh <file-stem> <width> <height> [suffix]
S=${SHOTS:-shots}; cd "$(dirname "$0")/../out" && mkdir -p "$S"
google-chrome --headless=new --no-sandbox --disable-gpu --hide-scrollbars --force-device-scale-factor=1.5 \
  --window-size=$2,$3 --virtual-time-budget=1500 --screenshot="$S/$1${4:+-$4}.png" \
  "file://$PWD/preview/$1.html" >/dev/null 2>&1
echo "$S/$1${4:+-$4}.png"
