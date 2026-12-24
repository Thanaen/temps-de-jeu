#!/usr/bin/env bash
# Le numéro de version du commit courant : <majeur>.<mineur>.<nombre de
# commits>. Chaque commit de main en a un plus grand que le précédent ; les
# deux premiers nombres viennent de Cargo.toml.
set -euo pipefail

cd "$(dirname "$0")/.."
# tr : sous Windows, jq finit ses lignes par CRLF.
base=$(cargo metadata --no-deps --format-version 1 |
    jq -r '.packages[] | select(.name == "temps-de-jeu") | .version' | tr -d '\r')
IFS=. read -r major minor _ <<< "$base"
echo "$major.$minor.$(git rev-list --count HEAD)"
