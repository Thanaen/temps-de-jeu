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
# Demande Blood (.github/actions/blood) et vpk 1.2.161 : c'est son Update.exe qui
# installe les mises à jour, et `tdj.update` parle le contrat de cette version.
#   dotnet tool install --global vpk --version 1.2.161
# Sous Linux, la machine se prépare avec scripts/setup-release-linux.sh.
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
mkdir -p "$3"
output=$(cd "$3" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
feed=${RELEASE_FEED:-https://github.com/Thanaen/temps-de-jeu/releases/latest/download/}
pack_id=${RELEASE_PACK_ID:-Thanaen.TempsDeJeu}
# Le titre nomme le raccourci et l'entrée des applications installées.
title="Temps de Jeu"
[[ -z ${RELEASE_PACK_ID:-} ]] || title="Temps de Jeu (essai)"
vpk=${VPK:-vpk}

# Le canal de Velopack. Une copie installée suit le canal de son paquet.
# L'AppImage se compile sur place : la glibc de la machine est la plus ancienne
# sur laquelle elle se lance.
case $platform in
    win-x64) channel=win host=Windows ;;
    linux-x64) channel=linux host="Linux x86_64" ;;
    linux-arm64) channel=linux-arm64 host="Linux aarch64" ;;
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
[[ -z $(ls -A "$output") ]] || fail "$output n'est pas vide : tout ce qu'il contient serait publié"

version=${RELEASE_VERSION:-$(bash "$root/scripts/release-version.sh")}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "numéro de version inattendu : $version"
echo "Temps de Jeu $version ($platform)"

# Construite dans une copie du commit, où s'écrit le numéro de version : le clone
# reste propre.
source=$root/target/release-source
rm -rf "$source"
mkdir -p "$source"
git -C "$root" -c core.autocrlf=false archive HEAD | tar -xf - -C "$source"
cd "$source"
bash scripts/set-version.sh "$version"

pack=$(mktemp -d)
trap 'rm -rf "$pack"' EXIT
exe=temps-de-jeu
[[ $platform != win-x64 ]] || exe=temps-de-jeu.exe
# Sans `generic`, Blood demande un processeur AVX2.
export BLOOD_CPU=generic
blood build temps_de_jeu.main -o "$pack/$exe"

if [[ $platform == win-x64 ]]; then
    # L'exécutable demande ces deux DLL, qu'un Windows neuf n'a pas. Visual C++ les
    # livre pour être jointes à une app ; les installer demanderait des droits
    # administrateur.
    vswhere="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
    crt=$("$vswhere" -latest -products '*' -find 'VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT/vcruntime140.dll' | tr -d '\r' | tail -1)
    [[ -n $crt ]] || fail "vcruntime140.dll introuvable : il faut Visual C++"
    crt=$(dirname "$(cygpath -u "$crt")")
    cp "$crt/vcruntime140.dll" "$crt/vcruntime140_1.dll" "$pack/"
elif readelf -d "$pack/$exe" | grep -q 'NEEDED.*wgpu'; then
    fail "wgpu-native n'est pas lié dans l'exécutable (scripts/setup-release-linux.sh)"
fi

# L'app lit ses polices à côté de l'exécutable.
mkdir "$pack/fonts"
cp pkg/ui/assets/fonts/*.ttf "$pack/fonts/"
cp LICENSE "$pack/LICENSE.txt"
cp pkg/ui/assets/icons/LICENSE "$pack/LICENSE-icons.txt"
cat pkg/ui/assets/fonts/OFL-*.txt > "$pack/LICENSE-fonts.txt"
toolchain=$(dirname "$(readlink -f "$(command -v blood)")")
# Sous Windows, l'exécutable de Blood est dans `bin`.
[[ -f $toolchain/THIRD-PARTY-NOTICES.md ]] || toolchain=$(dirname "$toolchain")
blood run tdj.notices.main -- "$pack/THIRD-PARTY-NOTICES.txt" "$platform" "$toolchain"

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
        --icon "$source/assets/icons/windows/temps-de-jeu.ico"
else
    "$vpk" "[linux]" pack "${options[@]}" --categories "Game;Utility" \
        --icon "$source/assets/icons/linux/hicolor/256x256/apps/temps-de-jeu.png"
fi
ls -l "$output"
