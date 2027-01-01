#!/usr/bin/env bash
# Écrit un numéro de version dans les sources, avant `blood build` : une
# compilation Blood ne reçoit aucune valeur du dehors. À lancer sur une copie
# jetable du dépôt, ou à défaire ensuite (`git restore pkg/core app`).
#
#   scripts/set-version.sh <x.y.z> [<numéro de build perso>]
set -euo pipefail

version=${1:?usage : set-version.sh <x.y.z> [<numéro de build perso>]}
build=${2:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "set-version.sh : numéro de version inattendu : $version" >&2; exit 1; }
[[ $build =~ ^[0-9]*$ ]] || { echo "set-version.sh : numéro de build inattendu : $build" >&2; exit 1; }
cd "$(dirname "$0")/.."

# Une ligne introuvable arrête tout : l'app se croirait plus vieille que toute
# version publiée.
replace() { # fichier, ligne cherchée (expression), ligne écrite
    [[ $(grep -cE "$2" "$1") == 1 ]] || { echo "set-version.sh : $1 n'a pas la ligne attendue" >&2; exit 1; }
    sed -i.bak -E "s|$2|$3|" "$1"
    rm "$1.bak"
}
replace pkg/core/version.blood '^pub const VERSION: str = ".*"' "pub const VERSION: str = \"$version\""
# La version que Windows montre dans les propriétés de l'exécutable.
replace app/package.blood '^    version: ".*"' "    version: \"$version\""
if [[ -n $build ]]; then
    replace app/perso/package.blood '^    version: ".*"' "    version: \"$version\""
    replace app/perso/build.blood '^pub const BUILD: u64 = [0-9]+' "pub const BUILD: u64 = $build"
fi
