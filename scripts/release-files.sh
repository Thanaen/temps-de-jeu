#!/usr/bin/env bash
# Construit la version du commit courant pour une plateforme, et ne garde que ses propres fichiers, sous leur nom
# publié. Lancé par .source/workflows/release.ts et .github/workflows/machines.yml.
#
#   scripts/release-files.sh {win-x64|linux-x64|linux-arm64} <dossier>
set -euo pipefail

platform=$1
mkdir -p "$2"
dist=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."

# De vpk vient le programme qui installe les mises à jour. `tdj.update` parle le contrat de cette version : la changer
# demande de vérifier les deux.
dotnet tool install --global vpk --version 1.2.161
export PATH="$HOME/.dotnet/tools:$PATH"

out=$(mktemp -d)
RELEASE_ANY_BRANCH=1 bash scripts/release.sh --target "$platform" "$out"

# Le paquet complet précédent, repris pour le différentiel, appartient à sa propre version.
version=$(bash scripts/release-version.sh)
for file in "$out"/*; do
    case $file in
        *.nupkg) [[ $file == *"-$version-"* ]] || continue ;;
    esac
    cp "$file" "$dist/"
done

# vpk nomme ses fichiers d'après l'identifiant ; ce qu'on télécharge à la main porte un nom lisible.
case $platform in
    win-x64) mv "$dist"/*-Setup.exe "$dist/TempsDeJeu-Setup.exe"; mv "$dist"/*-Portable.zip "$dist/TempsDeJeu-Portable.zip" ;;
    linux-x64) mv "$dist"/*.AppImage "$dist/TempsDeJeu-x86_64.AppImage" ;;
    linux-arm64) mv "$dist"/*.AppImage "$dist/TempsDeJeu-aarch64.AppImage" ;;
esac
ls -l "$dist"
