#!/usr/bin/env python3
"""Create the vX.Y.Z release on big-picture-doom-launcher and upload artifacts.

Usage: python release.py            (token from GH_TOKEN env or .tok file)

Steps:
  1. read main HEAD sha
  2. move tag to HEAD (delete + recreate ref) if it points elsewhere
  3. POST /releases  (target_commitish = HEAD sha)
  4. upload each dist/ asset as application/octet-stream
"""
import sys, os, json, urllib.request, urllib.error, urllib.parse

OWNER, REPO = "Ironsight-zz", "big-picture-doom-launcher"
TAG, NAME = "v0.1.7", "v0.1.7 - Big Picture Doom Launcher"
HERE = os.path.dirname(os.path.abspath(__file__))
DIST = os.path.join(HERE, "dist")
ASSETS = [
    "bpdl.flatpak",
    "bpdl-linux-x86_64.tar.gz",
    "bpdl-x86_64.AppImage",
    "bpdl_0.1.7_amd64.deb",
    "bpdl-win64.zip",
    "bpdl-win64.msi",
]
BODY = """**New in 0.1.7**
- **fix: the Linux client browser lists every file** - setting the client only offered `.exe` files, hiding real Linux clients (extensionless ELF binaries, `.AppImage` files); the picker now lists all files on Linux, Windows keeps the `.exe` filter
- the empty extension-filter case now lists everything instead of nothing (latent bug found in the same code path)
- `BPDL_DEMO=client` scripted-screenshot hook added so the browser fix is regression-testable

**New in 0.1.6**
- **fix: the Linux packages open a window again** - the 0.1.5 Linux artifacts were static musl builds, and a static executable has no runtime dynamic loader, so SDL2 could never dlopen its X11/Wayland stack: they died at startup with `video: wayland,x11 not available` on every Linux system. All four Linux packages are now dynamic glibc builds - the AppImage bundles the SDL2 libraries, the Flatpak carries SDL2 + SDL2_ttf as modules, the .deb declares its dependencies, the tar.gz links the system SDL2
- the dynamic binary needs glibc >= 2.34 (Ubuntu 22.04+, Debian 12+, Fedora 35+, the Steam Deck included) - the static build's zero-dependency promise could not display anything, so this is the honest trade
- every asset is now built from current main - the 0.1.5 binaries missed the Wayland screenshot readback retry fix
- Linux artifacts are built on the Fedora box; the CI Linux workflow now produces the same dynamic packages instead of the broken statics (Windows keeps building on CI)

**New in 0.1.5**\n- **session-aware video driver** - the launcher now picks the SDL video driver from the detected session: a Wayland session starts with native Wayland, an X11 session starts with X11, the other stays a fallback, so each desktop gets its native driver instead of a guessed one
- **rich video diagnostics** - when no video driver comes up, the session context (`SDL_VIDEODRIVER`, `WAYLAND_DISPLAY`, `DISPLAY`, `XDG_SESSION_TYPE`, `XDG_RUNTIME_DIR`) is printed, and a `dummy` driver pick is warned about
- a manually set `SDL_VIDEODRIVER` still overrides everything
- **font embedded in the binary** - the DooM font now ships inside the executable, so the launcher renders correctly wherever it is copied or run from (AppImage, .deb, flatpak, portable zip); a bundled `font.ttf` stays for backwards compatibility
- **OS-aware default paths** - the default WAD folder on Linux is now `~/.local/share/doom/wads` (XDG-aware, `XDG_DATA_HOME` honored) instead of the Windows-only `C:/games/doom/wads`; Windows is unchanged
- **BPDL_SHOT** - `--shot` with no path reads the `BPDL_SHOT` env var, and the launcher quits right after saving the screenshot, so scripted screenshot runs need no click on QUIT
- **fix: screenshots on Wayland no longer come out all black** - the renderer readback races the async buffer flip, so '--shot'/'BPDL_SHOT' now retries until it captures a frame that was actually drawn (verified 10/10 clean runs on Fedora 45 Plasma)

**New in 0.1.4**
- **fix: the static Linux build compiles again** - SDL's bundled XInput2 header forward-declared `XGenericEventCookie` next to Xlib.h's typedef, which clashed under the musl toolchain and killed the Linux workflow at the SDL2 compile step (`build-static` drops the forward typedef; SDL2_ttf now builds with `-DCMAKE_POLICY_VERSION_MINIMUM=3.5` and samples off)
- controller: **right** on a PWAD row parks the selection on that row's **X** button (white highlight), **A** removes the PWAD; left / up / down step back off it
- wad-folder browser dives into subfolders: **A** (X/A on a controller) enters a folder, **START** picks the open folder as the wad download target
- README: project status + warning
- **Windows MSI installer** - new `bpdl-win64.msi` asset: installs to Program Files with a Start Menu shortcut and an Add/Remove Programs entry

**New in 0.1.3**
- **fix: the Linux builds now compile both video drivers** - the static cross-build only baked in Wayland (zig cc hid libX11 from CMake's find_library, so CheckX11 silently skipped it), meaning an X11 session -- or any session where Wayland couldn't connect -- died with `video: "wayland,x11 not available"`. X11/XWayland is now in next to Wayland as a fallback, and the build verifies both drivers landed in the binary
- a video-driver failure now prints the session context (`SDL_VIDEODRIVER`, `WAYLAND_DISPLAY`, `DISPLAY`, `XDG_SESSION_TYPE`, `XDG_RUNTIME_DIR`) instead of a bare panic

**New in 0.1.2**
- controller: **right** on a PWAD row parks the selection on that row's **X** button (white highlight), **A** removes the PWAD; left / up / down step back off it
- wad-folder browser dives into subfolders: **A** (X/A on a controller) enters a folder, **START** picks the open folder as the wad download target
- wad-folder browser footer now lists the controls, plus a **SELECT FOLDER** button for mouse/touch

**New in 0.1.1**
- fixed PWAD launch args - multiple PWADs / PK3s now pass `-file` once per file instead of one comma-joined blob (Ultimate Doom Editor used to error out on them)
- the **X** button on an added PWAD row now removes it from the list
- COMPLEVEL in Settings is a popup list instead of a full tab's worth of rows
- PWAD browser accepts **.pk3** files for GZDoom / Ultimate Doom Editor

**Big Picture Doom Launcher** (BPDL) - a fullscreen DOOM launcher in Rust + SDL2 (native desktop resolution,
aspect kept), controller/touch-friendly, with an idgames wad browser.
Dark theme.

| Asset | Target | Install / run |
|---|---|---|
| `bpdl.flatpak` | Linux (any) | `flatpak --user install -y bpdl.flatpak` then `flatpak run io.github.ironsightzz.bpdl` |
| `bpdl-linux-x86_64.tar.gz` | Linux x86_64 | untar, run `bpdl` - dynamic build; needs system SDL2/SDL2_ttf (the AppImage/flatpak/deb carry them) |
| `bpdl-x86_64.AppImage` | Linux x86_64 | `chmod +x && ./bpdl-x86_64.AppImage` (needs FUSE or `--appimage-extract`) |
| `bpdl_0.1.6_amd64.deb` | Debian/Ubuntu | `sudo dpkg -i bpdl_0.1.6_amd64.deb` |
| `bpdl-win64.zip` | Windows x64 | unzip, run `bpdl.exe` (SDL2 DLLs bundled) |
| `bpdl-win64.msi` | Windows x64 | double-click or `msiexec /i bpdl-win64.msi` - installs to Program Files |
"""


def api(method, path, token, data=None, ctype="application/json", timeout=600, accept=None):
    if isinstance(data, dict):
        data = json.dumps(data).encode("utf-8")
    url = path if path.startswith("http") else "https://api.github.com" + path
    req = urllib.request.Request(url, data=data, method=method)
    req.add_header("Authorization", "Bearer " + token)
    req.add_header("User-Agent", "bpdl-release")
    if ctype:
        req.add_header("Accept", accept or ctype)
        req.add_header("Content-Type", ctype)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()


def main():
    tok = os.environ.get("GH_TOKEN")
    if not tok:
        tok = open(os.path.join(HERE, ".tok")).read().strip()

    # repo visibility + main sha
    st, b = api("GET", "/repos/%s/%s" % (OWNER, REPO), tok)
    if st != 200:
        sys.exit("repo lookup failed: %s %s" % (st, b[:200]))
    repo = json.loads(b)
    print("repo:", repo["full_name"], "private=%s" % repo["private"])
    st, b = api("GET", "/repos/%s/%s/git/refs/heads/main" % (OWNER, REPO), tok)
    main_sha = json.loads(b)["object"]["sha"]
    print("main HEAD:", main_sha[:12])

    # move tag if stale
    st, b = api("GET", "/repos/%s/%s/git/refs/tags/%s" % (OWNER, REPO, TAG), tok)
    tag_sha = json.loads(b)["object"]["sha"] if st == 200 else None
    print("tag %s ->" % TAG, (tag_sha or "MISSING")[:12])
    if tag_sha != main_sha:
        if tag_sha:
            api("DELETE", "/repos/%s/%s/git/refs/tags/%s" % (OWNER, REPO, TAG), tok)
        st, b = api("POST", "/repos/%s/%s/git/refs" % (OWNER, REPO), tok,
                    {"ref": "refs/tags/" + TAG, "sha": main_sha})
        print("tag %s ->" % TAG, "moved" if st in (200, 201) else "FAIL %s %s" % (st, b[:150]))

    # create release (idempotent: reuse existing)
    st, b = api("GET", "/repos/%s/%s/releases/tags/%s" % (OWNER, REPO, TAG), tok)
    if st == 200:
        rel = json.loads(b)
        if rel.get("body") != BODY:
            api("PATCH", "/repos/%s/%s/releases/%d" % (OWNER, REPO, rel["id"]), tok,
                {"body": BODY})
            print("release body refreshed")
        print("release (existing):", rel["html_url"])
    else:
        st, b = api("POST", "/repos/%s/%s/releases" % (OWNER, REPO), tok,
                    {"tag_name": TAG, "target_commitish": main_sha, "name": NAME,
                     "body": BODY, "draft": False, "prerelease": False})
        if st not in (200, 201):
            sys.exit("release create failed: %s %s" % (st, b[:300]))
        rel = json.loads(b)
        print("release:", rel["html_url"])
    # asset uploads go to the legacy uploads.github.com host (the release's
    # upload_url); the api.github.com asset route 404s on this repo.
    up_base = rel["upload_url"].split("{")[0]

    # drop any leftover test assets (tiny/upl/hdra probes)
    st, b = api("GET", "/repos/%s/%s/releases/%d/assets" % (OWNER, REPO, rel["id"]), tok)
    for a in (json.loads(b) if st == 200 else []):
        if a["name"] not in ASSETS:
            api("DELETE", "/repos/%s/%s/releases/assets/%d" % (OWNER, REPO, a["id"]), tok)
            print("removed test asset:", a["name"])

    # replace assets already attached (re-runs refresh rebuilt artifacts)
    have = {a["name"]: a["id"] for a in rel.get("assets", [])}
    for name in ASSETS:
        path = os.path.join(DIST, name)
        if not os.path.exists(path):
            print("MISSING on disk:", name)
            continue
        if name in have:
            api("DELETE", "/repos/%s/%s/releases/assets/%d" % (OWNER, REPO, have[name]), tok)
            print("replaced stale asset:", name)
        data = open(path, "rb").read()
        st, b = api("POST",
                   up_base + "?name=" + urllib.parse.quote(name),
                   tok, data, ctype="application/octet-stream", accept="application/json",
                   timeout=600)
        if st in (200, 201):
            a = json.loads(b)
            print("uploaded %-26s %6.2f MB  %s" % (name, len(data) / 1e6, a["browser_download_url"]))
        else:
            print("UPLOAD FAIL %s: %s" % (name, b[:200]))
    print("done")


if __name__ == "__main__":
    main()