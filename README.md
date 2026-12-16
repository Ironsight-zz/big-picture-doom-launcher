# Big Picture Doom Launcher

**BPDL** - fullscreen, gamepad/touch-friendly launcher for DOOM, written in Rust + SDL2,
built for game-console-style PCs: native-resolution fullscreen, dark theme, controller/touch friendly.
Pick your IWAD, pick your PWADs, pick your favorite client, launch. A built-in
**idgames wad/mod browser** searches Doomworld's (mirror) servers and downloads wads straight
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

I'm going to make it easier to compile in my next release, right now it was kinda setup for building on my home network, as I was getting out my proof of concept before really making the build process... easy for other users. I was compiling on a network linux build box, hence why it says the fedora box. So please, for now just use the binaries in the releases until I fix that.

### Running

**Windows:**
Run the exe - Can control with mouse clicks, arrow keys on kb, or game controller (controller has to be plugged in before running)

**Linux:**
Download AppImages for dsda-doom, uzdoom and put them in a folder of your choosing. After that you need to set the appimages (including the bdpl appimage) as executable. Go into your favorite terminal and do:
```
## example, use the real path and appimage filename. capitolizaion matter, it must match the filename
chmod +x /path/to/appimage/uzdoom.AppImage
```
or in KDE Plasma's file manager, just right click, go to properties, permissions tab and click the executable checkbox for each doom engine.

Or you can use a doom binary from your favorite package manager, and select them in the launcher. Use your own legally owned iwads from doom3 bfg edition, doom1+2, or even freedoom/chex quest/etc. Also works with heretic/hexen wads if your source port allows. On steam deck/bazzite for handhelds, you must launch with steam big picture mode for joystick support possibly, as steamos treats controllers differently in desktop mode, though I Think there's a way to switch it to normal controller using a key combo. So in desktop mode, open steam, add a non-steam game, select the AppImage (or static binary you extracted) and then add selected games to steam. Then in game mode, go to library>non steam games and it will be in there.
