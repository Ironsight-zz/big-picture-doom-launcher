# Changelog

All notable changes to the Big Picture Doom Launcher.

## [0.1.7] - 2026-12-11

### Fixed
- **Client-slot browser lists ALL files on Linux** (`9e01e23`, `140fff2`) — previously the
  Linux listing was filtered to `.exe`-style names only, which caused:
  - folders being selected as the binary, and
  - empty/broken listings in large directories (e.g. `~/Downloads`)
- Verified on the Fedora box by loading `/usr/bin` (1500+ files incl. symlinks): no crash,
  all items listed. Confirmed working by the user on the ASUS ROG Ally X (Bazzite).

## [0.1.6] - 2026-12-11

### Changed
- Linux packages are now **dynamic glibc** builds (`e79a315`) — static musl binaries cannot
  dlopen SDL video drivers, which made the 0.1.5 Linux artifacts broken for actual gameplay.
- Added dnf/Fedora packaging support (`5bb972f`) so all Linux builds can be produced and
  tested on the Fedora box.

### Fixed
- Flatpak: build SDL2 modules **out-of-tree** (`f43e907`) — SDL's cmake refuses in-tree builds.
- Flatpak: install modules to `/app` (`1a27897`) — flatpak-builder's sandbox has read-only `/usr`.
- Flatpak: set `LD_LIBRARY_PATH` for `/app/lib64` (`dba4bc6`) — flatpak 1.18 exports it empty.

## [0.1.5] - 2026-12-11

### Added
- **Embedded font** (`03426ca`) — no `font.ttf` file needed next to the binary anymore.
- **OS-aware default WAD folder.**
- **`BPDL_SHOT` diagnostic mode** — screenshot capture for headless/CI verification.
- Session-aware SDL video driver + video diagnostics (`40762d2`) — first steps of handheld support.

### Fixed
- `BPDL_SHOT` retries readback until the frame is actually drawn (`02fb356`).

---

## Project notes (established 2026-12-11)

- **All Linux builds happen on the Fedora box** (Thunderstruck) — never via GitHub Actions CI.
  CI is only used for Windows builds (MSI/zip) that can't be cross-built.
- **Static musl can't run SDL windowed apps** on Linux — ship dynamic glibc for anything
  that opens a window.
- v0.1.7 is the first release confirmed working on the ASUS ROG Ally X running Bazzite.
