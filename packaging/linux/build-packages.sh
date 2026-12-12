#!/usr/bin/env bash
# Builds the dynamic glibc x86_64 Linux release of the Big Picture Doom Launcher
# and packages it as dist/bpdl-linux-x86_64.tar.gz (binary + font + README).
#
# Why dynamic and not static musl: SDL2 loads the X11 and Wayland stacks with
# dlopen() at runtime. A fully static executable has no runtime dynamic loader,
# so those dlopens can never succeed - a static build dies at startup with
# "video: wayland,x11 not available" without ever trying to reach a display
# server. Every Linux package (tar.gz / deb / flatpak / AppImage) therefore
# uses this dynamic binary; the AppImage and flatpak carry the SDL libraries
# themselves, the deb declares its dependencies.
#
# Runtime floor: glibc >= 2.34 (the pidfd_* symbols Rust std references are
# weak), i.e. Ubuntu 22.04+, Debian 12+, Fedora 35+ and similar.
#
# Usage: bash packaging/linux/build-packages.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

mkdir -p dist
SUDO=""
if [ "$(id -u)" != 0 ] && command -v sudo >/dev/null 2>&1; then SUDO="sudo"; fi

# ---- 0. host deps: system SDL2 + SDL2_ttf (dev packages) ----------------------
need_sdl=0
pkg-config --exists sdl2 2>/dev/null || need_sdl=1
pkg-config --exists SDL2_ttf 2>/dev/null || need_sdl=1
if [ "$need_sdl" = 1 ]; then
  if command -v dnf >/dev/null 2>&1; then
    echo "==> installing SDL2/SDL2_ttf dev packages (dnf)"
    $SUDO dnf install -y SDL2-devel SDL2_ttf-devel pkgconf-pkg-config
  elif command -v apt-get >/dev/null 2>&1; then
    echo "==> installing SDL2/SDL2_ttf dev packages (apt)"
    $SUDO apt-get update -y >/dev/null
    $SUDO apt-get install -y libsdl2-dev libsdl2-ttf-dev pkg-config
  else
    echo "==> no known package manager; assuming SDL2/SDL2_ttf dev packages are installed"
  fi
fi
pkg-config --exists sdl2 || { echo "ERROR: SDL2 not found - install SDL2-devel / libsdl2-dev" >&2; exit 1; }
pkg-config --exists SDL2_ttf || { echo "ERROR: SDL2_ttf not found - install SDL2_ttf-devel / libsdl2-ttf-dev" >&2; exit 1; }

# .cargo/config.toml may carry a Windows-only RUSTFLAGS (sandbox linker path).
# Harmless here (nonexistent -L dirs are ignored), but neutralize it anyway.
CARGO_BAK=""
if [ -f "$ROOT/.cargo/config.toml" ] && grep -q RUSTFLAGS "$ROOT/.cargo/config.toml"; then
  mv "$ROOT/.cargo/config.toml" "$ROOT/.cargo/config.toml.packaging.bak"
  CARGO_BAK=1
fi

# ---- 1. build (dynamic glibc binary against the system SDL2) -------------------
echo "==> cargo build --release"
cargo build --release
EXE="target/release/bpdl"
[ -f "$EXE" ] || { echo "ERROR: $EXE missing" >&2; exit 1; }

# ---- 2. verify ------------------------------------------------------------------
# The binary must be dynamically linked against the system SDL2. A static build
# (musl or statically linked SDL2) cannot dlopen SDL's X11/Wayland video
# drivers and dies with "video: wayland,x11 not available" - that is exactly
# the bug this script replaces.
if ! file "$EXE" | grep -q "dynamically linked"; then
  echo "ERROR: $EXE is not dynamically linked - a static build cannot display anything" >&2
  exit 1
fi
if ! ldd "$EXE" | grep -q "libSDL2-2.0.so.0"; then
  echo "ERROR: $EXE does not link the system libSDL2" >&2
  exit 1
fi
echo "==> ok: dynamic glibc binary linked against system SDL2"

if [ -n "$CARGO_BAK" ]; then mv "$ROOT/.cargo/config.toml.packaging.bak" "$ROOT/.cargo/config.toml"; fi

# ---- 3. package ------------------------------------------------------------------
BUNDLE="dist/bpdl-linux-x86_64"
mkdir -p "$BUNDLE"
cp -f "$EXE" "$BUNDLE/bpdl"
cp -f font.ttf "$BUNDLE/font.ttf"
cp -f packaging/README.md "$BUNDLE/README.md" 2>/dev/null || true
tar -czf dist/bpdl-linux-x86_64.tar.gz -C dist bpdl-linux-x86_64
echo "==> done: dist/bpdl-linux-x86_64.tar.gz"
