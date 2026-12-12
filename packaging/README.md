# Packaging - Windows portable, AppImage, Flatpak

Repo root is this directory. Three targets:

| target | what it is | how to build |
|---|---|---|
| Windows x64 portable zip | exe + SDL2 dlls + font, extract and run | `packaging/windows/build-windows.ps1` |
| `bpdl-x86_64.AppImage` | self-contained Linux binary | `packaging/appimage/build-appimage.sh` |
| Flatpak (Flathub-ready) | `bpdl.yaml` manifest | `flatpak-builder` |

## Vendored libs (Windows)
`libs/` holds SDL2.dll, SDL2.lib, SDL2_ttf.dll, SDL2_ttf.lib (MSVC x64).
`build-windows.ps1` sets `RUSTFLAGS=-L libs` for linking. Keep these in the repo
so CI and other machines build without hunting for the SDK.

## Font
`font.ttf` = DooM (Alex Crawford, dafont.com/doom.font — free for personal use).
Loaded next to the binary on Linux/Flatpak/AppImage and bundled in the Windows zip.
Windows also falls back to Segoe UI. Previous font (Montserrat, SIL OFL) kept as
`font_montserrat_backup.ttf` in the repo root if you want to revert.

## Windows portable
```
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/windows/build-windows.ps1
```
Produces `dist/bpdl-win64/` and `dist/bpdl-win64.zip`.
Settings (`bpdl.cfg`) are written next to the exe.

## AppImage (Linux x86_64)
Run natively, in WSL, or on a Steam Deck (desktop mode):
```
bash packaging/appimage/build-appimage.sh
```
Optional argument: path to a prebuilt binary (skips cargo build and the SDL2 dev
packages; CI reuses the dynamic binary here).
Produces `dist/bpdl-x86_64.AppImage`. The script installs the SDL2 dev
packages if missing (needs sudo), bundles the runtime SDL/freetype libs into
`AppDir/lib`, and `AppRun` points `LD_LIBRARY_PATH` there. Config lands in
`~/.config/bpdl/bpdl.cfg` (AppImage/Flatpak mounts are read-only).

## Flatpak / Flathub
Manifest: `bpdl.yaml` (Platform 25.08 + Sdk; SDL2 + SDL2_ttf modules built in the
SDK, plus one bpdl module). The bpdl module installs the prebuilt dynamic binary
from `dist/flatpak-stage`, staged by:
```
bash packaging/flatpak/build-flatpak.sh [binary]
```
The script stages the binary + font + desktop/icon, installs the runtime and SDK with
flatpak remote-add/install (system install as root, user install otherwise - matching
flatpak-builder's own choice), runs flatpak-builder (`--repo=build/repo`) and bundles
`build/repo` to `dist/bpdl.flatpak`. Flatpak's export check only exports icons whose
filename starts with the app id, so the staged icon is renamed to
`io.github.ironsightzz.bpdl.png` and the staged desktop file's `Icon=` rewritten to
match (the repo-wide `packaging/bpdl.desktop` keeps `Icon=bpdl` for the deb/AppImage).
Test it:
```
flatpak --user install -y dist/bpdl.flatpak
flatpak run io.github.ironsightzz.bpdl
```
Flathub: `io.github.ironsightzz.bpdl` must match your GitHub user (io.github namespace) -
change the id, or submit the repo to flathub/flathub with the manifest under `flatpak/`.
For submission, switch the bpdl module's `sources` from the staged dir to a git URL/tag.

## Config location
- Windows: `bpdl.cfg` next to the exe (an old `launcher.cfg`/`launcher.toml` beside the
  exe is still read on first run, then the name migrates to `bpdl.cfg`).
- Linux/Flatpak/AppImage: `~/.config/bpdl/bpdl.cfg` (XDG). One-time migrations copy an
  old `doom-launcher/launcher.cfg` or exe-relative cfg forward.

## CI
`.github/workflows/build.yml` builds the Windows portable zip on push (plus a dynamic
AppImage as a guard).
`.github/workflows/build-linux.yml` (workflow_dispatch or tag `v*`) builds the four
Linux targets from the dynamic glibc binary: `tar.gz`, AppImage, `.deb` and Flatpak
bundle - artifacts under the run. Per project policy the Fedora box builds and
publishes the Linux artifacts; CI is the fallback. A static musl build is deliberately
not used anywhere: a static executable cannot dlopen SDL2's X11/Wayland stack. Repo
root must be this directory.
