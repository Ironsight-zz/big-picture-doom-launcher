#!/usr/bin/env bash
# Builds a fully-static x86_64 Linux (musl) release of the Big Picture Doom Launcher.
# Run on x86_64 Linux: WSL2 Ubuntu 22.04+, Steam Deck (desktop mode), or CI.
# Produces dist/bpdl-linux-x86_64.tar.gz  (static binary + font + README)
#
# How it works:
#   * SDL2 is built static from source. SDL_X11_SHARED / SDL_WAYLAND_SHARED
#     (both default ON) make SDL2 dlopen the X11 and Wayland stacks at runtime,
#     so the binary needs no X11/Wayland libs at build time -- only headers.
#     Wayland headers (libwayland-dev) enable the native Wayland driver; X11
#     headers (libx11-dev) enable the X11 driver -- the fallback for X11 sessions
#     and XWayland on Wayland desktops. CheckX11() gets its lib paths from the
#     multiarch hint block in section 1 because find_library() is blind to them
#     under zig cc, and a post-build grep verifies both dlopen names really
#     landed in the binary. Steam Deck / Bazzite ship all those system libs.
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
    libxcursor-dev libxfixes-dev libfreetype-dev libharfbuzz-dev \
    libwayland-dev libxkbcommon-dev libegl-dev >/dev/null
elif command -v dnf >/dev/null 2>&1; then
  need=()
  command -v cmake >/dev/null || need+=(cmake)
  command -v dpkg-deb >/dev/null || need+=(dpkg)
  command -v flatpak-builder >/dev/null || need+=(flatpak-builder)
  command -v pkg-config >/dev/null || need+=(pkgconf-pkg-config)
  command -v gcc >/dev/null || need+=(gcc gcc-c++ make)
  command -v wget >/dev/null || need+=(wget)
  if [ ${#need[@]} -gt 0 ]; then
    echo "==> installing missing build deps (dnf): ${need[*]}"
    $SUDO dnf install -y "${need[@]}" >/dev/null
  fi
else
  echo "==> no known package manager; assuming build deps are installed"
fi

if ! rustup target list --installed 2>/dev/null | grep -q "^${TARGET}$"; then
  echo "==> adding rust target ${TARGET}"
  rustup target add "$TARGET"
fi

# ---- 0b. self-contained musl C toolchain (zig cc) ----------------------------
# Force every CMake build below (SDL2, SDL2_ttf, harfbuzz) to compile for musl
# instead of the host glibc gcc.  The stock apt musl-tools wrapper (musl-gcc)
# turns out to be header soup on Ubuntu runners: <sys/types.h> resolves into
# /usr/include/x86_64-linux-musl but <features.h> falls back to glibc's
# /usr/include/features.h, whose features-time64.h then dies on
# bits/wordsize.h (the glibc multiarch dir is not in the search path).
# Instead of fighting that, compile the C side with `zig cc -target
# x86_64-linux-musl`: zig ships a complete musl headers+libc, so there is no
# system-header mixing at all.  Rust's own musl toolchain is self-contained
# and unaffected by this.
ZIG_VER="${ZIG_VER:-0.17.1}"
ZIG_SHA="${ZIG_SHA:-3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a}"
ZIG_TARBALL="zig-x86_64-linux-${ZIG_VER}.tar.xz"
if command -v zig >/dev/null 2>&1; then
  ZIGCMD="$(command -v zig)"
else
  ZIGCMD="$ROOT/.linux-static/zig/zig"
  if [ ! -x "$ZIGCMD" ]; then
    echo "==> downloading zig ${ZIG_VER} (self-contained musl toolchain)"
    mkdir -p "$(dirname "$ZIGCMD")"
    wget -qO "$SRCDIR/$ZIG_TARBALL" "https://ziglang.org/download/${ZIG_VER}/${ZIG_TARBALL}"
    echo "${ZIG_SHA}  $SRCDIR/$ZIG_TARBALL" | sha256sum -c - >/dev/null
    tar xJf "$SRCDIR/$ZIG_TARBALL" -C "$(dirname "$ZIGCMD")" --strip-components=1
  fi
fi
WRAPDIR="$ROOT/.linux-static/bin"
mkdir -p "$WRAPDIR"
# rustc forwards --target=<rust triple> down to C compilers, and zig cannot
# parse rust triples ("unknown" is not a zig OS), so the wrappers strip any
# such --target and pin the musl target themselves.
printf '#!/usr/bin/env bash\n# rustc forwards --target=<rust triple> to C compilers; zig cannot parse\n# rust triples (unknown OS), so strip them and pin the musl target.\nargs=()\nfor a in "$@"; do\n  case "$a" in\n    --target=*-unknown-linux-musl|--target=*-unknown-linux-gnu) ;;\n    # the zig linker supplies its own crt defining _start/_start_c, so drop the\n    # self-contained rcrt1.o from rust so the entry point is defined once.\n    */self-contained/rcrt1.o) ;;\n    *) args+=("$a") ;;\n  esac\ndone\nexec "%s" cc -target x86_64-linux-musl "${args[@]}"\n' "$ZIGCMD" > "$WRAPDIR/musl-cc"
printf '#!/usr/bin/env bash\n# rustc forwards --target=<rust triple> to C compilers; zig cannot parse\n# rust triples (unknown OS), so strip them and pin the musl target.\nargs=()\nfor a in "$@"; do\n  case "$a" in\n    --target=*-unknown-linux-musl|--target=*-unknown-linux-gnu) ;;\n    # the zig linker supplies its own crt defining _start/_start_c, so drop the\n    # self-contained rcrt1.o from rust so the entry point is defined once.\n    */self-contained/rcrt1.o) ;;\n    *) args+=("$a") ;;\n  esac\ndone\nexec "%s" c++ -target x86_64-linux-musl "${args[@]}"\n' "$ZIGCMD" > "$WRAPDIR/musl-c++"
chmod +x "$WRAPDIR/musl-cc" "$WRAPDIR/musl-c++"
export CC="$WRAPDIR/musl-cc"
export CXX="$WRAPDIR/musl-c++"
export ZIG_GLOBAL_CACHE_DIR="$ROOT/.linux-static/zig-cache"
# fail fast with a real compile+link, not just preprocessing: -fsyntax-only
# writes no object file, which trips zig's cache rename into a FileNotFound
# error even when the toolchain itself is fine.
printf 'int main(void){return 0;}\n' > "$SRCDIR/probe.c"
"$WRAPDIR/musl-cc" "$SRCDIR/probe.c" -o "$SRCDIR/probe" \
  || { echo "ERROR: musl-cc probe failed (zig toolchain broken?)" >&2; exit 1; }
echo "==> C/C++ toolchain: $($ZIGCMD version 2>/dev/null || echo zig)"

# ---- 1. SDL2 (static; X11+Wayland loaded at runtime) ------------------------
if [ ! -f "$PREFIX/lib/libSDL2.a" ]; then
  echo "==> building SDL2 ($SDL2_REF)"
  [ -d "$SRCDIR/SDL" ] || git clone --depth 1 --branch "$SDL2_REF" \
    https://github.com/libsdl-org/SDL "$SRCDIR/SDL"
  # zig cc rejects SDL_x11xinput2.h's forward typedef once Xlib.h (included first
  # by every SDL X11 TU) has already typedef'd the struct: "typedef redefinition
  # with different types" kills the X11 driver build. Xlib.h always precedes this
  # header in SDL's own X11 sources, so dropping the forward declaration is safe.
  SDLXI2="$SRCDIR/SDL/src/video/x11/SDL_x11xinput2.h"
  if [ -f "$SDLXI2" ] && grep -q "^typedef struct XGenericEventCookie XGenericEventCookie;$" "$SDLXI2"; then
    sed -i '/^typedef struct XGenericEventCookie XGenericEventCookie;$/d' "$SDLXI2"
  fi
  # zig cc -target x86_64-linux-musl leaves CMAKE_REQUIRED_* polluted once
  # Wayland is found; CheckPTHREAD's link test then fails and SDL aborts the
  # whole configure ("Threads are needed by many SDL subsystems"). Reset the
  # check state around CheckPTHREAD so its test compiles cleanly.
  SDLCHK="$SRCDIR/SDL/cmake/sdlchecks.cmake"
  if [ -f "$SDLCHK" ] && ! grep -q "CHECKSTATE-FOR-PTHREAD" "$SDLCHK"; then
    sed -i '/^macro(CheckPTHREAD)$/a cmake_push_check_state(RESET) # CHECKSTATE-FOR-PTHREAD' "$SDLCHK"
    sed -i '/CHECKSTATE-FOR-PTHREAD/,/endmacro()/{ s/^endmacro()$/cmake_pop_check_state()\n&/ }' "$SDLCHK"
  fi
  # CheckX11() finds its libraries with plain find_library(), which is blind to
  # the Debian multiarch dir (/usr/lib/x86_64-linux-gnu) when cross-compiling
  # with zig cc -- CMAKE_LIBRARY_ARCHITECTURE is never detected from zig's
  # implicit dirs, libX11.so counts as "missing", and CheckX11() silently skips
  # the whole X11 video driver. (Wayland survived because pkg_check_modules
  # hands over the dirs explicitly.) The binary then only had Wayland and died
  # on an X11 session with: video: "wayland,x11 not available". Feed each X11
  # lib's absolute path into the cache vars CheckX11() reads; find_library()
  # honors an already-set cache entry.
  x11so() { # libX11.so -> absolute path if present
    local d
    for d in /usr/lib /usr/lib64 /usr/lib/x86_64-linux-gnu /usr/lib/aarch64-linux-gnu; do
      [ -e "$d/$1" ] && { echo "$d/$1"; return 0; }
    done
    return 1
  }
  X11FLAGS=""
  for pair in "X11:X11" "Xext:XEXT" "Xcursor:XCURSOR" "Xi:XI" "Xfixes:XFIXES" \
              "Xrandr:XRANDR" "Xrender:XRENDER" "Xss:XSS"; do
    p="$(x11so "lib${pair%%:*}.so" || true)"
    if [ -n "$p" ]; then X11FLAGS="$X11FLAGS -D${pair##*:}_LIB=${p}"; fi
  done
  echo "==> X11 cache hints:${X11FLAGS:- (none found - X11 driver may be skipped)}"
  cmake -S "$SRCDIR/SDL" -B "$SRCDIR/SDL/build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$PREFIX" \
    -DSDL_SHARED=OFF -DSDL_STATIC=ON -DSDL_X11=ON -DSDL_X11_SHARED=ON \
    -DSDL_WAYLAND=ON -DSDL_WAYLAND_SHARED=ON \
    -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF ${X11FLAGS}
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
    -DBUILD_SHARED_LIBS=OFF \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DSDL2TTF_SAMPLES=OFF
  cmake --build "$SRCDIR/SDL_ttf/build" --target install -j"$(nproc)"
fi

# ---- 2b. freetype / harfbuzz fallback builds if vendoring didn't install them --
if [ ! -f "$PREFIX/lib/libfreetype.a" ]; then
  echo "==> building freetype ($FREETYPE_REF) [fallback]"
  [ -d "$SRCDIR/freetype" ] || git clone --depth 1 --branch "$FREETYPE_REF" \
    https://github.com/freetype/freetype "$SRCDIR/freetype"
  ( cd "$SRCDIR/freetype" && CC="$WRAPDIR/musl-cc" ./configure --prefix="$PREFIX" \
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
# rustc links through bare "cc" by default, which resolves to the runner's
# system gcc; GNU ld then dies with "failed to set dynamic section sizes: bad
# value" on the static-pie link of zig-built objects.  Point rustc at the
# wrapper so zig's lld performs the final link instead.
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER="$WRAPDIR/musl-cc"
echo "==> cargo build --target ${TARGET}"
PKG_CONFIG_PATH="$PCDIR${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}" \
  PKG_CONFIG_ALLOW_CROSS=1 \
  PKG_CONFIG=pkg-config \
  cargo build --release --target "$TARGET"

EXE="target/$TARGET/release/bpdl"
[ -f "$EXE" ] || { echo "ERROR: $EXE missing" >&2; exit 1; }

# ---- verify both video drivers really landed in the binary -----------------------
# The dlopen names ("libX11.so.6", "libwayland-client.so.0") are string literals
# that only exist when those drivers were compiled in. Without this check a
# silently skipped driver ships and the user gets "video: not available" on their
# machine with nothing pointing at the cause.
for need in "libX11.so.6" "libwayland-client.so.0"; do
  if ! grep -a -q -- "$need" "$EXE"; then
    echo "ERROR: $EXE has no '$need' string - an SDL video driver didn't compile" >&2
    exit 1
  fi
done
echo "==> driver check ok: X11 + Wayland dlopen names present in binary"

[ -n "$CARGO_BAK" ] && mv "$ROOT/.cargo/config.toml.linux-static.bak" "$ROOT/.cargo/config.toml"

# ---- 6. package ------------------------------------------------------------------
BUNDLE="dist/bpdl-linux-x86_64"
mkdir -p "$BUNDLE"
cp -f "$EXE" "$BUNDLE/bpdl"
cp -f font.ttf "$BUNDLE/font.ttf"
cp -f packaging/README.md "$BUNDLE/README.md" 2>/dev/null || true
tar -czf dist/bpdl-linux-x86_64.tar.gz -C dist bpdl-linux-x86_64
echo "==> done: dist/bpdl-linux-x86_64.tar.gz"