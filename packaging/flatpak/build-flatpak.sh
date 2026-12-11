#!/usr/bin/env bash
# Builds dist/bpdl.flatpak: stages the prebuilt binary into dist/flatpak-stage,
# installs the runtime/SDK matching flatpak-builder's target (system as root,
# user otherwise), builds with flatpak-builder and bundles the result.
# Usage: build-flatpak.sh [binary]   (default target/x86_64-unknown-linux-musl/release/bpdl)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
BIN="${1:-target/x86_64-unknown-linux-musl/release/bpdl}"
[ -f "$BIN" ] || { echo "missing binary: $BIN - build it first or pass the path"; exit 1; }
if ! command -v flatpak-builder >/dev/null 2>&1; then
  echo "installing flatpak + flatpak-builder..."
  if command -v apt-get >/dev/null 2>&1; then
    sudo apt-get update -qq
    sudo apt-get install -y flatpak flatpak-builder
  else
    sudo dnf install -y flatpak flatpak-builder
  fi
fi
STAGE="dist/flatpak-stage"
rm -rf "$STAGE"; mkdir -p "$STAGE/packaging/icon"
cp "$BIN" "$STAGE/bpdl"
cp font.ttf "$STAGE/font.ttf"
# flatpak only exports icons whose name starts with the app id, and the staged
# desktop file's Icon= must match that name (the shared copy keeps Icon=bpdl
# for the deb/AppImage, which install it under that plain name).
sed 's/^Icon=bpdl$/Icon=io.github.ironsightzz.bpdl/' packaging/bpdl.desktop > "$STAGE/packaging/bpdl.desktop"
cp packaging/icon/bpdl.png "$STAGE/packaging/icon/io.github.ironsightzz.bpdl.png"
# flatpak-builder uses the system installation as root, the user installation otherwise
if [ "$(id -u)" -eq 0 ]; then
  flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
  flatpak install --noninteractive flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08
else
  flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
  flatpak install --user --noninteractive flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08
fi
flatpak-builder --repo=build/repo build bpdl.yaml
flatpak build-bundle build/repo dist/bpdl.flatpak io.github.ironsightzz.bpdl
echo "flatpak: dist/bpdl.flatpak"
