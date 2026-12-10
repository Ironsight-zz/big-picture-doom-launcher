# Big Picture Doom Launcher - WIP! Don't bother downloading at this time for other than windows, I am working on the linux cross compile.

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

### Linux static (musl)

```
bash packaging/linux/build-static.sh  # needs rustup + cmake + X11 headers
```

Builds SDL2 / SDL2_ttf / freetype / harfbuzz as static libs, then
`cargo build --target x86_64-unknown-linux-musl`. Output:
`dist/bpdl-linux-x86_64.tar.gz`. SDL2 dlopens the X11 stack at
runtime, so the only runtime deps are the system X11 libraries every
desktop ships (Steam Deck included).

The same build runs in CI: `.github/workflows/build-linux-static.yml`
(dispatch or tag `v*`).
