#!/usr/bin/env bash
# Builds bpdl-x86_64.AppImage on x86_64 Linux (native, WSL, or Steam Deck).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
# Optional argument: path to a prebuilt binary (skips cargo build and the SDL2 dev
# packages). With no argument the dynamic glibc build (target/release) is used when
# it exists -- that is what ships. A static musl binary is deliberately not an
# option: a static executable has no runtime dynamic loader, so SDL2 can never
# dlopen its X11/Wayland stack and the launcher dies at startup with
# "video: wayland,x11 not available". Only if target/release is missing is one built.
PREBUILT="${1:-}"
BIN="$PREBUILT"
if [ -z "$BIN" ]; then
  [ -f target/release/bpdl ] && BIN="target/release/bpdl"
fi
if [ -z "$BIN" ]; then
  command -v cargo >/dev/null 2>&1 || { echo "rustup/cargo not found - install rust first"; exit 1; }
  if ! pkg-config --exists sdl2 2>/dev/null || ! pkg-config --exists SDL2_ttf 2>/dev/null; then
    echo "installing SDL2 dev packages (needs sudo)..."
    if command -v apt-get >/dev/null 2>&1; then
      sudo apt-get update -qq
      sudo apt-get install -y libsdl2-dev libsdl2-ttf-dev
    else
      sudo dnf install -y SDL2-devel SDL2_ttf-devel
    fi
  fi
  cargo build --release
  BIN="target/release/bpdl"
fi
echo "==> binary: $BIN"
APPDIR="$ROOT/dist/AppDir"
rm -rf "$APPDIR"; mkdir -p "$APPDIR/bin" "$APPDIR/lib"
cp "$BIN" "$APPDIR/bin/"
cp font.ttf "$APPDIR/bin/"
cp packaging/bpdl.desktop "$APPDIR/bpdl.desktop"
cp packaging/icon/bpdl.png "$APPDIR/bpdl.png"
# Bundle every resolved runtime lib except the glibc core (libc/libm/pthread/...
# must match the host loader). The old name whitelist silently skipped anything
# not listed -- a native build shipped a libbz2.so.1.0 dependency no host was
# guaranteed to have, and a machine without it died at exec. ldd on the static
# musl build lists nothing, so a static-binary image bundles no libs at all.
{ ldd "$BIN" 2>/dev/null || true; } | sed -n 's/.*=> \([^ ]*\).*/\1/p' | while read -r f; do
  case "$(basename "$f")" in
    ld-*|libc.so*|libm.so*|libpthread.so*|libdl.so*|librt.so*|libutil.so*|libresolv.so*|libanl.so*|libnsl.so*|libBrokenLocale.so*) continue ;;
  esac
  cp -L "$f" "$APPDIR/lib/"
done
cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/lib:${LD_LIBRARY_PATH:-}"
exec "$HERE/bin/bpdl" "$@"
EOF
chmod +x "$APPDIR/AppRun"
TO="$ROOT/dist/appimagetool"
if [ ! -x "$TO" ]; then
  dl() { curl -fL "$1" -o "$2" 2>/dev/null || wget -q "$1" -O "$2"; }
  dl "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" "$TO" \
    || dl "https://github.com/AppImage/appimagetool/releases/latest/download/appimagetool-x86_64.AppImage" "$TO"
  chmod +x "$TO"
fi
OUT="$ROOT/dist/bpdl-x86_64.AppImage"
"$TO" "$APPDIR" "$OUT" || "$TO" --appimage-extract-and-run "$APPDIR" "$OUT" || true
if [ ! -f "$OUT" ]; then
  found="$(ls -t "$ROOT"/dist/*.AppImage 2>/dev/null | grep -v appimagetool | head -1 || true)"
  [ -n "$found" ] && mv "$found" "$OUT"
fi
echo "AppImage: $OUT"
