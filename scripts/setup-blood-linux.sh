#!/usr/bin/env bash
# Pose sous Ubuntu ce dont `ui` a besoin pour compiler : Clang, wgpu-native et
# les bibliothèques de fenêtre, avec le rendu logiciel, Xvfb et D-Bus que les
# tests et un lancement sans écran demandent. Le compilateur Blood s'installe à part (README).
#
# Tout va dans les dossiers du système, sans variable d'environnement : le shell
# de Pullfrog ne garde que PATH, HOME et quelques noms fixes.
set -euo pipefail

WGPU_VERSION=v29.0.1.1
case $(uname -m) in
  x86_64) WGPU_ARCH=x86_64 WGPU_SHA256=95a4d90c071005a98d03eab348beaa6b07e16eb00d1dcdb9f8348f75eb97ec5a ;;
  aarch64) WGPU_ARCH=aarch64 WGPU_SHA256=015fcdf1dbae82e614a783cc38017e5399ae0927a889fe9b69c9b664bc61b47a ;;
  *) echo "setup-blood-linux.sh : architecture inconnue" >&2; exit 1 ;;
esac

as_root() { if [ "$(id -u)" -eq 0 ]; then "$@"; else sudo "$@"; fi; }

export DEBIAN_FRONTEND=noninteractive
as_root apt-get update -qq
as_root apt-get install -y -qq --no-install-recommends \
  ca-certificates curl git unzip pkg-config libc6-dev libstdc++-14-dev \
  clang-19 lld-19 \
  libwayland-dev wayland-protocols libxkbcommon-dev libxkbcommon-x11-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxcb-cursor-dev libxcb-icccm4-dev \
  libxcb-image0-dev libxcb-keysyms1-dev libxcb-randr0-dev libxcb-render-util0-dev \
  libxcb-shape0-dev libxcb-sync-dev libxcb-xfixes0-dev libxcb-xinput-dev libxcb-xkb-dev \
  libfreetype-dev libharfbuzz-dev libfontconfig-dev libdbus-1-dev \
  libvulkan1 mesa-vulkan-drivers \
  xvfb xauth dbus dbus-x11 x11-utils x11-apps xdotool imagemagick

if [ "$(cat /usr/local/share/wgpu-native.version 2>/dev/null)" != "$WGPU_VERSION" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf -- "$tmp"' EXIT
  curl -fsSL --proto '=https' -o "$tmp/wgpu.zip" \
    "https://github.com/gfx-rs/wgpu-native/releases/download/$WGPU_VERSION/wgpu-linux-$WGPU_ARCH-release.zip"
  echo "$WGPU_SHA256  $tmp/wgpu.zip" | sha256sum --check --quiet
  unzip -q "$tmp/wgpu.zip" -d "$tmp/wgpu"
  as_root cp -r "$tmp/wgpu/include/." /usr/local/include/
  as_root install -m 0755 "$tmp/wgpu/lib/libwgpu_native.so" /usr/local/lib/
  as_root ldconfig
  echo "$WGPU_VERSION" | as_root tee /usr/local/share/wgpu-native.version > /dev/null
fi

# /usr/local/bin passe avant /usr/bin, où l'image des runners a son propre clang.
for tool in clang clang++ ld.lld llvm-ar; do
  if [ -x "/usr/lib/llvm-19/bin/$tool" ]; then
    as_root ln -sf "/usr/lib/llvm-19/bin/$tool" "/usr/local/bin/$tool"
  fi
done
clang --version | head -1
