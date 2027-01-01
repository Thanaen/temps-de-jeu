#!/usr/bin/env bash
# Pose sous Linux (x86_64 ou arm64) le compilateur Blood de `workspace.blood`, dans ~/.blood/bin.
# Clang et les bibliothèques de fenêtre viennent de setup-blood-linux.sh.
set -euo pipefail

# v0.0.28. À changer avec `toolchain` dans workspace.blood et .github/actions/blood.
commit=c3b7430d145ebedb7248e0b92a86780d14c8c211
sha256=29e42b571c5a519500dd65a94a285d20ade25f9a953f78c935f139309b526251

cd "$(dirname "$0")/.."
version=$(sed -nE 's/.*toolchain: "([0-9.]+)".*/\1/p' workspace.blood)
installer=$(mktemp)
trap 'rm -f -- "$installer"' EXIT
curl -fsSL --retry 5 --proto '=https' -o "$installer" "https://raw.githubusercontent.com/anomalyco/blood/$commit/tools/install/install.sh"
echo "$sha256  $installer" | sha256sum --check --quiet
sh "$installer" --root "$HOME/.blood" --version "$version"
