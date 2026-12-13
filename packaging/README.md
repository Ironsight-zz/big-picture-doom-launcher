# Packaging - portable zip, AppImage, Linux tar.gz

Repo root is this directory. Three release targets (portable by design - no
installers, no package managers):

| target | what it is | how to build |
|---|---|---|
| `bpdl-win64.zip` | Windows x64 portable: exe + SDL2 dlls + font, extract and run | `packaging/windows/build-windows.ps1` |
| `bpdl-x86_64.AppImage` | self-contained Linux binary (SDL2 bundled) | `packaging/appimage/build-appimage.sh` |
| `bpdl-linux-x86_64.tar.gz` | dynamic glibc binary + font + README (needs system SDL2/SDL2_ttf) | `packaging/linux/build-packages.sh` |

Dropped from the release set: the Windows MSI installer (never offered an
install-folder choice; a zip is all this project needs), the `.deb`
(`packaging/linux/build-deb.sh` removed) and the Flatpak bundle (build code
kept in `packaging/flatpak/` but no longer built or shipped).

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

## Flatpak (kept in-repo, not shipped)
The Flatpak build code stays under `packaging/flatpak/` (manifest `bpdl.yaml`,
stager `build-flatpak.sh`) but the bundle is no longer a release asset. If it
ever comes back: `bash packaging/flatpak/build-flatpak.sh [binary]` produces
`dist/bpdl.flatpak`.

## Config location
- Windows: `bpdl.cfg` next to the exe (an old `launcher.cfg`/`launcher.toml` beside the
  exe is still read on first run, then the name migrates to `bpdl.cfg`).
- Linux (AppImage / tar.gz): `~/.config/bpdl/bpdl.cfg` (XDG). One-time migrations copy an
  old `doom-launcher/launcher.cfg` or exe-relative cfg forward.

## CI
`.github/workflows/build.yml` builds the Windows portable zip on push (plus a dynamic
AppImage as a guard). No MSI: the WiX toolset fetch and MSI build step are gone.
`.github/workflows/build-linux.yml` (workflow_dispatch or tag `v*`) builds the two
Linux targets from the dynamic glibc binary - `tar.gz` and AppImage - artifacts
under the run. Per project policy the Fedora box builds and publishes the Linux
artifacts; CI is the fallback. A static musl build is deliberately not used
anywhere: a static executable cannot dlopen SDL2's X11/Wayland stack (that is
the 0.1.5/0.1.6 lesson - the tar.gz stays dynamic). Repo root must be this
directory.
