# Big Picture Doom Launcher

**BPDL** - fullscreen, gamepad/touch-friendly launcher for DOOM, written in Rust + SDL2,
built for game-console-style PCs: native-resolution fullscreen (letterboxed
800x600 design), dark theme, controller/touch friendly.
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

### Running

Windows:
Run the exe - Can control with mouse clicks, arrow keys on kb, or game controller (controller has to be plugged in before running)

Linux:
Download AppImages for dsda-doom, uzdoom and put them in a folder of your choosing or use a doom binary from your favorite package manager, and select them in the launcher. Also works for binaries of doom ports. use your own legally owned iwads from doom3 bfg edition, doom1+2, or even freedoom/chex quest/etc. Also works with heretic/hexen wads if your source port allows. On steam deck/bazzite for handhelds, you must launch with steam big picture mode for joystick support. So in desktop mode, open steam, add a non-steam game, select the AppImage (or static binary you extracted) and then add selected games to steam. Then in game mode, go to library>non steam games and it will be in there.

AI Disclosure - This was made with Qwen4 locally on my own hardware (no datacenter use) in which I HEAVILY steered the development and performed a lot of testing on 3 computers running windows, fedora 25 and Bazzite (for the handheld). If this is a problem for you, don't download it. I have done SDL development in the past for some time, but this was more or less a test to see if I could have it make good code. That being said, if you find any big bugs, let me know! I'll get in there and fix it. Obviously I haven't tested every scenario in 3 days of development ^_^
