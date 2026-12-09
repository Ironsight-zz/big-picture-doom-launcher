#!/usr/bin/env bash
# Builds a fully-static x86_64 Linux (musl) release of the Big Picture Doom Launcher.
# Run on x86_64 Linux: WSL2 Ubuntu 22.04+, Steam Deck (desktop mode), or CI.
# Produces dist/bpdl-linux-x86_64.tar.gz  (static binary + font + README)
#
# How it works:
#   * SDL2 is built static from source. SDL_X11_SHARED (default ON) makes SDL2
#     dlopen the X11 stack at runtime, so the binary needs no X11 libs at build
#     time -- only the headers. The Steam Deck ships all of those system libs.
#   * SDL2_ttf is built with SDL2TTF_VENDORED=ON, which compiles freetype and
#     harfbuzz as static libraries too (fallback builds below if not installed).
#   * Rust builds via the static-link + use-pkgconfig features; the script
#     writes any missing .pc files so the linker resolves SDL2/SDL2_ttf/
#     freetype/harfbuzz by name.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

PREFIX="$ROOT/.linux-static/prefix"
SRCDIR="$ROOT/.linux-static/src"
TARGET="x86_64-unknown-linux-musl"
SDL2_REF="${SDL2_REF:-release-2.32.0}"
SDL2_TTF_REF="${SDL2_TTF_REF:-release-2.24.0}"
FREETYPE_REF="${FREETYPE_REF:-STABLE-2_13_2}"
HARFBUZZ_REF="${HARFBUZZ_REF:-11.3.1}"

mkdir -p "$PREFIX/lib/pkgconfig" "$SRCDIR" dist
SUDO=""

# .cargo/config.toml may carry a Windows-only RUSTFLAGS (sandbox linker path).
# Harmless here (nonexistent -L dirs are ignored), but neutralize it anyway.
CARGO_BAK=""
if [ -f "$ROOT/.cargo/config.toml" ] && grep -q RUSTFLAGS "$ROOT/.cargo/config.toml"; then
  mv "$ROOT/.cargo/config.toml" "$ROOT/.cargo/config.toml.linux-static.bak"
  CARGO_BAK=1
fi
if [ "$(id -u)" != 0 ] && command -v sudo >/dev/null 2>&1; then SUDO="sudo"; fi

# ---- 0. host deps -----------------------------------------------------------
if command -v apt-get >/dev/null 2>&1; then
  echo "==> installing build deps"
  $SUDO apt-get update -y >/dev/null || true
  $SUDO apt-get install -y build-essential cmake pkg-config git wget ca-certificates \
    musl-dev musl-tools \
    libx11-dev libxext-dev libxi-dev libxrandr-dev libxss-dev \
    libxcursor-dev libxfixes-dev libfreetype-dev libharfbuzz-dev >/dev/null
else
  echo "==> apt-get not found; assuming build deps are installed"
fi

if ! rustup target list --installed 2>/dev/null | grep -q "^${TARGET}$"; then
  echo "==> adding rust target ${TARGET}"
  rustup target add "$TARGET"
fi

# Force every CMake build below (SDL2, SDL2_ttf, harfbuzz) to compile with the
# musl toolchain rather than the host glibc gcc.  Otherwise the static musl
# link fails with a wall of undefined glibc symbols (__snprintf_chk, ftello64,
# __isoc23_*, _dl_x86_cpu_features, ...).
export CC=musl-gcc
export CXX=musl-g++

# ---- 1. SDL2 (static; X11 loaded at runtime) --------------------------------
if [ ! -f "$PREFIX/lib/libSDL2.a" ]; then
  echo "==> building SDL2 ($SDL2_REF)"
  [ -d "$SRCDIR/SDL" ] || git clone --depth 1 --branch "$SDL2_REF" \
    https://github.com/libsdl-org/SDL "$SRCDIR/SDL"
  cmake -S "$SRCDIR/SDL" -B "$SRCDIR/SDL/build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DSDL_SHARED=OFF -DSDL_STATIC=ON -DSDL_X11=ON -DSDL_X11_SHARED=ON \
    -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF
  cmake --build "$SRCDIR/SDL/build" --target install -j"$(nproc)"
fi
if [ ! -f "$PREFIX/lib/pkgconfig/sdl2.pc" ]; then
  {
    echo "prefix=$PREFIX"
    echo "name=sdl2"
    echo "description=Simple DirectMedia Layer"
    echo "version=2.32.0"
    echo "Libs: -lSDL2"
    echo "Cflags: -I$PREFIX/include"
  } > "$PREFIX/lib/pkgconfig/sdl2.pc"
fi

# ---- 2. SDL2_ttf (vendored freetype + harfbuzz) ------------------------------
if [ ! -f "$PREFIX/lib/libSDL2_ttf.a" ]; then
  echo "==> building SDL2_ttf ($SDL2_TTF_REF, vendored freetype/harfbuzz)"
  [ -d "$SRCDIR/SDL_ttf" ] || git clone --depth 1 --branch "$SDL2_TTF_REF" \
    --recurse-submodules https://github.com/libsdl-org/SDL_ttf "$SRCDIR/SDL_ttf"
  cmake -S "$SRCDIR/SDL_ttf" -B "$SRCDIR/SDL_ttf/build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$PREFIX" -DSDL2TTF_VENDORED=ON \
    -DBUILD_SHARED_LIBS=OFF
  cmake --build "$SRCDIR/SDL_ttf/build" --target install -j"$(nproc)"
fi

# ---- 2b. freetype / harfbuzz fallback builds if vendoring didn't install them --
if [ ! -f "$PREFIX/lib/libfreetype.a" ]; then
  echo "==> building freetype ($FREETYPE_REF) [fallback]"
  [ -d "$SRCDIR/freetype" ] || git clone --depth 1 --branch "$FREETYPE_REF" \
    https://github.com/freetype/freetype "$SRCDIR/freetype"
  ( cd "$SRCDIR/freetype" && CC=musl-gcc ./configure --prefix="$PREFIX" \
      --enable-static --disable-shared && make -j"$(nproc)" && make install )
fi
if [ ! -f "$PREFIX/lib/libharfbuzz.a" ]; then
  echo "==> building harfbuzz ($HARFBUZZ_REF) [fallback]"
  [ -d "$SRCDIR/harfbuzz" ] || git clone --depth 1 --branch "$HARFBUZZ_REF" \
    https://github.com/harfbuzz/harfbuzz "$SRCDIR/harfbuzz"
  cmake -S "$SRCDIR/harfbuzz" -B "$SRCDIR/harfbuzz/build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$PREFIX" -DBUILD_SHARED_LIBS=OFF -DHB_HAVE_FREETYPE=ON \
    -DHB_BUILD_TESTS=OFF
  cmake --build "$SRCDIR/harfbuzz/build" --target install -j"$(nproc)"
fi

# ---- 3. .pc files for the Rust static link -----------------------------------
PCDIR="$PREFIX/lib/pkgconfig"
write_pc() { # name version desc libs
  local f="$PCDIR/$1.pc"
  [ -f "$f" ] || {
    {
      echo "prefix=$PREFIX"
      echo "name=$1"; echo "description=$3"; echo "version=$2"
      echo "Libs: $4"
      echo "Cflags: -I$PREFIX/include"
    } > "$f"
  }
}
write_pc SDL2_ttf 2.24.0 "SDL2_ttf static" "-lSDL2_ttf"
write_pc freetype  2.13.2 "Freetype"       "-lfreetype"
write_pc harfbuzz  11.3.1 "HarfBuzz"      "-lharfbuzz"

# ---- 4. static link features for sdl2-sys ------------------------------------
echo "==> enabling static-link + use-pkgconfig features"
cp Cargo.toml Cargo.toml.linux-static.bak
if ! grep -q '"use-pkgconfig"' Cargo.toml; then
  sed -i 's/\(sdl2[^=]*= *{[^}]*features = \["ttf"\)\]/\1, "use-pkgconfig", "static-link"\]/' Cargo.toml
fi
grep -q '"static-link"' Cargo.toml || {
  echo "ERROR: could not patch Cargo.toml -- edit the sdl2 features by hand" >&2
  exit 1
}

# ---- 5. build --------------------------------------------------------------------
echo "==> cargo build --target ${TARGET}"
PKG_CONFIG_PATH="$PCDIR${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}" \
  PKG_CONFIG_ALLOW_CROSS=1 \
  PKG_CONFIG=pkg-config \
  cargo build --release --target "$TARGET"

EXE="target/$TARGET/release/bpdl"
[ -f "$EXE" ] || { echo "ERROR: $EXE missing" >&2; exit 1; }

[ -n "$CARGO_BAK" ] && mv "$ROOT/.cargo/config.toml.linux-static.bak" "$ROOT/.cargo/config.toml"

# ---- 6. package ------------------------------------------------------------------
BUNDLE="dist/bpdl-linux-x86_64"
mkdir -p "$BUNDLE"
cp -f "$EXE" "$BUNDLE/bpdl"
cp -f font.ttf "$BUNDLE/font.ttf"
cp -f packaging/README.md "$BUNDLE/README.md" 2>/dev/null || true
tar -czf dist/bpdl-linux-x86_64.tar.gz -C dist bpdl-linux-x86_64
echo "==> done: dist/bpdl-linux-x86_64.tar.gz"