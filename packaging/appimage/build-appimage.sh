#!/usr/bin/env bash
# Builds bpdl-x86_64.AppImage on x86_64 Linux (native, WSL, or Steam Deck).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
# Optional argument: path to a prebuilt binary (skips cargo build and the SDL2 dev
# packages). CI builds the static musl binary first and reuses it here.
PREBUILT="${1:-}"
if [ -n "$PREBUILT" ]; then
  echo "==> using prebuilt binary: $PREBUILT"
else
  command -v cargo >/dev/null 2>&1 || { echo "rustup/cargo not found - install rust first"; exit 1; }
  if ! pkg-config --exists sdl2 2>/dev/null || ! pkg-config --exists SDL2_ttf 2>/dev/null; then
    echo "installing SDL2 dev packages (needs sudo)..."
    sudo apt-get update -qq
    sudo apt-get install -y libsdl2-dev libsdl2-ttf-dev
  fi
  cargo build --release
fi
APPDIR="$ROOT/dist/AppDir"
rm -rf "$APPDIR"; mkdir -p "$APPDIR/bin" "$APPDIR/lib"
cp "${PREBUILT:-target/release/bpdl}" "$APPDIR/bin/"
cp font.ttf "$APPDIR/bin/"
cp packaging/bpdl.desktop "$APPDIR/bpdl.desktop"
cp packaging/icon/bpdl.png "$APPDIR/bpdl.png"
# bundle every non-glibc runtime lib the binary needs
{ ldd "${PREBUILT:-target/release/bpdl}" 2>/dev/null || true; } | sed -n 's/.*=> \([^ ]*\).*/\1/p' | while read -r f; do
  case "$(basename "$f")" in
    libSDL2*.so*|libfreetype*.so*|libpng*.so*|libz*.so*|libstdc++*.so*|libgcc*.so*) cp -L "$f" "$APPDIR/lib/" ;;
  esac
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
