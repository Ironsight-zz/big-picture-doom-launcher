# Big Picture Doom Launcher

**BPDL** - fullscreen, gamepad/touch-friendly launcher for DOOM, written in Rust + SDL2,
built for game-console-style PCs: native-resolution fullscreen (letterboxed
800x600 design), dark theme, controller/touch friendly.
Pick your IWAD, pick your PWADs, favorite your clients, launch. A built-in
**idgames browser** searches Doomworld's servers and downloads wads straight
into your wad folder.

Tabs: **Games** / **Download** / **Settings** - dark theme, native-res fullscreen.

## Building

### Windows (x86_64)

```
packaging/windows/build-windows.ps1   # rustup + MSVC; SDL2/SDL2_ttf in libs/
```

Produces `dist/bpdl-win64.zip` (exe + font + DLLs + README).

### Linux (x86_64, dynamic glibc)

```
bash packaging/linux/build-packages.sh  # needs rustup + SDL2/SDL2_ttf dev packages
```

Builds the dynamic binary against the system SDL2 and packages
`dist/bpdl-linux-x86_64.tar.gz`. A static musl build is deliberately not
shipped: SDL2 dlopens the X11/Wayland stacks at runtime and a static
executable has no dynamic loader, so it dies at startup with
`video: wayland,x11 not available`. The AppImage/deb/flatpak scripts
package the same dynamic binary. Linux artifacts are built on the Fedora
box; `.github/workflows/build-linux.yml` (dispatch or tag `v*`) is the CI
fallback.
