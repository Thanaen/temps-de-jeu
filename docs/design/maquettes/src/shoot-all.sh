#!/bin/bash
# Capture tous les artboards à leur taille déclarée (out/boards.json).
cd "$(dirname "$0")"
node -e 'for (const b of JSON.parse(require("fs").readFileSync("../out/boards.json"))) console.log(b.file, b.w, b.h)' | while read f w h; do ./shoot.sh "$f" "$w" "$h" >/dev/null; done; ls ../out/${SHOTS:-shots} | wc -l
