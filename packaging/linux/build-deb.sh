#!/usr/bin/env bash
# Builds a .deb package from a prebuilt dynamic bpdl binary.
# Usage: build-deb.sh [binary]   (default target/release/bpdl)
# Produces dist/bpdl_<version>_amd64.deb
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
BIN="${1:-target/release/bpdl}"
[ -f "$BIN" ] || { echo "missing binary: $BIN - build it first or pass the path"; exit 1; }
VERSION="$(sed -n 's/^version = \"\(.*\)\"/\1/p' Cargo.toml | head -1)"
[ -n "$VERSION" ] || VERSION="0.0.0"
NAME="bpdl_${VERSION}_amd64"
PKG="dist/$NAME"
OUT="dist/$NAME.deb"
rm -rf "$PKG"
mkdir -p "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/applications" "$PKG/usr/share/icons/hicolor/512x512/apps"
cp "$BIN" "$PKG/usr/bin/bpdl"
cp font.ttf "$PKG/usr/bin/font.ttf"
cp packaging/bpdl.desktop "$PKG/usr/share/applications/io.github.ironsightzz.bpdl.desktop"
cp packaging/icon/bpdl.png "$PKG/usr/share/icons/hicolor/512x512/apps/bpdl.png"
SIZE="$(du -sk "$PKG" | cut -f1)"
cat > "$PKG/DEBIAN/control" <<EOF
Package: bpdl
Version: $VERSION
Architecture: amd64
Maintainer: Ironsight-zz <ironsight-zz@users.noreply.github.com>
Installed-Size: $SIZE
Section: games
Priority: optional
Depends: libc6, libgcc-s1 | libgcc1, libsdl2-2.0-0, libsdl2-ttf-2.0-0, libbz2-1.0, liblzma5
Homepage: https://github.com/Ironsight-zz/big-picture-doom-launcher
Description: Big Picture Doom Launcher
 Steam-like launcher for classic DOOM WADs, mods and ports.
 Dynamic glibc binary linked against the system SDL2; its libraries
 are pulled in as package dependencies.
EOF
command -v dpkg-deb >/dev/null 2>&1 || { echo "dpkg-deb not found - install dpkg-dev"; exit 1; }
dpkg-deb --build "$PKG" "$OUT" 2>/dev/null || dpkg-deb --build "$PKG"
if [ ! -f "$OUT" ]; then
  found="$(ls -t dist/*.deb 2>/dev/null | head -1 || true)"
  [ -n "$found" ] && mv "$found" "$OUT"
fi
rm -rf "$PKG"
echo "deb: $OUT"
