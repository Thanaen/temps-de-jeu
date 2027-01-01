#!/usr/bin/env bash
# Pose sous Ubuntu 22.04 (x86_64 ou arm64) ce dont une version Linux a besoin
# (contracts/packaging.md). C'est la glibc de cette image, 2.35, qui décide des
# systèmes où l'AppImage se lance. À lancer avant
# install-blood-linux.sh.
#
# Deux écarts avec setup-blood-linux.sh, qui fait le reste :
#   - Clang 19 et libstdc++ 14 viennent de leurs dépôts : Ubuntu 22.04 ne les a pas ;
#   - wgpu-native est lié dans l'exécutable. Blood n'écrit que /usr/local/lib dans
#     le chemin de recherche des bibliothèques et refuse $ORIGIN : une .so livrée
#     dans l'AppImage ne serait pas trouvée.
set -euo pipefail

case $(uname -m) in
    x86_64) arch=x86_64 sha256=95a4d90c071005a98d03eab348beaa6b07e16eb00d1dcdb9f8348f75eb97ec5a ;;
    aarch64) arch=aarch64 sha256=015fcdf1dbae82e614a783cc38017e5399ae0927a889fe9b69c9b664bc61b47a ;;
    *) echo "setup-release-linux.sh : architecture inconnue" >&2; exit 1 ;;
esac
here=$(cd "$(dirname "$0")" && pwd)
as_root() { if [ "$(id -u)" -eq 0 ]; then "$@"; else sudo "$@"; fi; }
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

# Les deux clés sont vérifiées par leur empreinte.
add_repository() { # nom, adresse de la clé, empreinte, ligne `deb` sans ses options
    # apt refuse un dépôt déclaré deux fois avec des clés différentes.
    if grep -rqsF "${4%% *}" /etc/apt/sources.list /etc/apt/sources.list.d; then return; fi
    curl -fsSL --proto '=https' -o "$tmp/$1.asc" "$2"
    gpg --batch --quiet --with-colons --show-keys "$tmp/$1.asc" | grep -q "^fpr:*$3:" ||
        { echo "setup-release-linux.sh : clé inattendue pour $1" >&2; exit 1; }
    as_root install -D -m 0644 "$tmp/$1.asc" "/etc/apt/keyrings/$1.asc"
    echo "deb [signed-by=/etc/apt/keyrings/$1.asc] $4" | as_root tee "/etc/apt/sources.list.d/$1.list" > /dev/null
}
add_repository llvm https://apt.llvm.org/llvm-snapshot.gpg.key 6084F3CF814B57C1CF12EFD515CF4D18AF4F7421 \
    "https://apt.llvm.org/jammy llvm-toolchain-jammy-19 main"
add_repository ubuntu-toolchain \
    "https://keyserver.ubuntu.com/pks/lookup?op=get&search=0x60C317803A41BA51845E371A1E9377A2BA9EF27F" \
    60C317803A41BA51845E371A1E9377A2BA9EF27F \
    "https://ppa.launchpadcontent.net/ubuntu-toolchain-r/test/ubuntu jammy main"

bash "$here/setup-blood-linux.sh"
# vpk en a besoin pour écrire l'AppImage et le paquet différentiel.
as_root apt-get install -y -qq --no-install-recommends squashfs-tools zstd

version=$(cat /usr/local/share/wgpu-native.version)
curl -fsSL --proto '=https' -o "$tmp/wgpu.zip" \
    "https://github.com/gfx-rs/wgpu-native/releases/download/$version/wgpu-linux-$arch-release.zip"
echo "$sha256  $tmp/wgpu.zip" | sha256sum --check --quiet
unzip -q "$tmp/wgpu.zip" -d "$tmp/wgpu"
# Sans la .so à côté, `-lwgpu_native` prend la bibliothèque statique.
as_root rm -f /usr/local/lib/libwgpu_native.so
as_root install -m 0644 "$tmp/wgpu/lib/libwgpu_native.a" /usr/local/lib/
as_root ldconfig
