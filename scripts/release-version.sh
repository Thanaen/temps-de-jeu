#!/usr/bin/env bash
# Le numéro de version du commit courant : <majeur>.<mineur>.<nombre de
# commits>. Chaque commit de main en a un plus grand que le précédent ; les
# deux premiers nombres viennent de pkg/core/version.blood.
set -euo pipefail

cd "$(dirname "$0")/.."
base=$(sed -nE 's/^pub const VERSION: str = "([0-9]+\.[0-9]+)\.[0-9]+"\r?$/\1/p' pkg/core/version.blood)
[[ -n $base ]] || { echo "release-version.sh : pas de version dans pkg/core/version.blood" >&2; exit 1; }
echo "$base.$(git rev-list --count HEAD)"
