#!/usr/bin/env bash
# Construit la version installable de Temps de Jeu pour une plateforme
# (specs/001-suivi-temps-de-jeu/contracts/packaging.md) : l'installeur ou
# l'AppImage, les paquets de mise à jour et la liste que lisent les copies
# installées. Le workflow Release le lance et publie le dossier rendu.
#
#   scripts/release.sh --target {win-x64|linux-x64|linux-arm64} <dossier>
#
# Une version vient d'un clone propre et complet de main, pour que son numéro
# désigne toujours le même code. Pour un essai :
#   RELEASE_ANY_BRANCH=1   accepte une autre branche ;
#   FIRST_RELEASE=1        ne cherche pas de version précédente ;
#   RELEASE_FEED=<adresse> la prend ailleurs que sur GitHub ;
#   RELEASE_PACK_ID=<id>   construit une app à part, qui n'est pas la vraie ;
#   RELEASE_VERSION=<x.y.z> impose le numéro.
# RELEASE_NO_FETCH=1 : l'appelant a déjà mis origin/main à jour.
#
# Demande jq et vpk, dans la version de la crate velopack (Cargo.lock) : c'est
# son Update.exe qui installe les mises à jour.
#   dotnet tool install --global vpk --version <version>
# Sous Linux, vpk demande aussi mksquashfs (squashfs-tools) et zstd.
set -euo pipefail

usage() {
    echo "usage : release.sh --target {win-x64|linux-x64|linux-arm64} <dossier>" >&2
    exit 2
}
fail() {
    echo "release.sh : $*" >&2
    exit 1
}

[[ $# -eq 3 && $1 == --target ]] || usage
platform=$2
output=$3
root=$(cd "$(dirname "$0")/.." && pwd)
feed=${RELEASE_FEED:-https://github.com/Thanaen/temps-de-jeu/releases/latest/download/}
pack_id=${RELEASE_PACK_ID:-Thanaen.TempsDeJeu}
# Le titre nomme le raccourci et l'entrée des applications installées.
title="Temps de Jeu"
[[ -z ${RELEASE_PACK_ID:-} ]] || title="Temps de Jeu (essai)"
vpk=${VPK:-vpk}
target_dir=${CARGO_TARGET_DIR:-$root/target}

# Le canal de Velopack et la cible Rust. Une copie installée suit le canal de
# son paquet. L'AppImage se compile sur place : la glibc de la machine est la
# plus ancienne sur laquelle elle se lance.
case $platform in
    win-x64) channel=win target=x86_64-pc-windows-msvc host=Windows ;;
    linux-x64) channel=linux target=x86_64-unknown-linux-gnu host="Linux x86_64" ;;
    linux-arm64) channel=linux-arm64 target=aarch64-unknown-linux-gnu host="Linux aarch64" ;;
    *) usage ;;
esac
here=$(uname -sm)
[[ $OSTYPE != msys && $OSTYPE != cygwin ]] || here=Windows
[[ $here == "$host" ]] || fail "$platform se construit sur $host"

[[ -z $(git -C "$root" status --porcelain) ]] || fail "le clone a des fichiers modifiés ou non suivis"
[[ $(git -C "$root" rev-parse --is-shallow-repository) == false ]] ||
    fail "clone superficiel : son nombre de commits n'est pas celui de main"
if [[ ${RELEASE_ANY_BRANCH:-} != 1 ]]; then
    [[ ${RELEASE_NO_FETCH:-} == 1 ]] || git -C "$root" fetch --quiet origin main
    [[ $(git -C "$root" rev-parse HEAD) == $(git -C "$root" rev-parse origin/main) ]] ||
        fail "une version vient de origin/main (RELEASE_ANY_BRANCH=1 pour un essai)"
fi
[[ ! -e $output || -z $(ls -A "$output") ]] || fail "$output n'est pas vide : tout ce qu'il contient serait publié"

version=${RELEASE_VERSION:-$(bash "$root/scripts/release-version.sh")}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "numéro de version inattendu : $version"
echo "Temps de Jeu $version ($platform)"

# Sans VCRUNTIME140.dll à installer à côté de l'exécutable.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static"
export TDJ_VERSION=$version CARGO_TARGET_DIR=$target_dir
cargo build --release --locked -p temps-de-jeu --target "$target" --manifest-path "$root/Cargo.toml"

pack=$(mktemp -d)
trap 'rm -rf "$pack"' EXIT
exe=temps-de-jeu
[[ $platform != win-x64 ]] || exe=temps-de-jeu.exe
cp "$target_dir/$target/release/$exe" "$pack/"
cp "$root/LICENSE" "$pack/LICENSE.txt"
cp "$root/crates/ui/assets/icons/LICENSE" "$pack/LICENSE-icons.txt"
cat "$root"/crates/ui/assets/fonts/OFL-*.txt > "$pack/LICENSE-fonts.txt"
(cd "$root" && cargo run --locked --quiet -p tdj-notices -- "$pack/THIRD-PARTY-NOTICES.txt" "$target")

mkdir -p "$output"
# La version précédente, d'où vpk tire le paquet différentiel. Une version ne
# sort jamais sans lui par erreur : la première le dit.
if [[ ${FIRST_RELEASE:-} != 1 ]]; then
    "$vpk" download http --channel "$channel" --url "$feed" --outputDir "$output" ||
        fail "pas de version précédente à $feed (FIRST_RELEASE=1 pour la première)"
fi
options=(--runtime "$platform" --channel "$channel"
    --packId "$pack_id" --packVersion "$version" --packTitle "$title" --packAuthors Thanaen
    --packDir "$pack" --mainExe "$exe" --outputDir "$output")
if [[ $platform == win-x64 ]]; then
    "$vpk" "[win]" pack "${options[@]}" --shortcuts StartMenuRoot \
        --icon "$root/assets/icons/windows/temps-de-jeu.ico"
else
    "$vpk" "[linux]" pack "${options[@]}" --categories "Game;Utility" \
        --icon "$root/assets/icons/linux/hicolor/256x256/apps/temps-de-jeu.png"
fi
ls -l "$output"
