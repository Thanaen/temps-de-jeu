#!/usr/bin/env bash
# Les essais de la CI sur l'espace de travail Blood du dossier courant. Lancé par .source/workflows/ci.ts et
# .github/workflows/machines.yml.
#
#   scripts/essais.sh [<exécutable à construire>...]
set -euo pipefail

run() { echo "== $*"; "$@"; }
run blood pkg lock
run git diff --exit-code -- package.lock
run blood check
run blood lint
run blood test
out=$(mktemp -d)
for target in "$@"; do run blood build "$target" -o "$out/$target"; done
