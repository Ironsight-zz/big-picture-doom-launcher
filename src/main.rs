// ==================== BIG PICTURE DOOM LAUNCHER (BPDL) ====================
// fullscreen launcher sized to the display's native resolution: gamepad +
// touch friendly. 800x600 design space, letterbox-scaled to any aspect ratio.
// tabs: GAMES (iwad/pwad/client selection + play) / DOWNLOAD (idgames)

#![cfg_attr(windows, windows_subsystem = "windows")]

use sdl2::event::Event;
use sdl2::controller::{Axis, Button, GameController};
use sdl2::pixels::Color;
use sdl2::keyboard::Keycode;
use sdl2::rect::Rect;
use sdl2::render::Canvas;
use sdl2::video::Window;
use sdl2::ttf::Font;
use sdl2::rwops::RWops;

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::Arc;


const W: i32 = 800;
const H: i32 = 600;
static EMBEDDED_FONT: &[u8] = include_bytes!("../font.ttf");

const ROW_H: i32 = 52;

const C_BG: Color = Color { r: 0x12, g: 0x12, b: 0x1b, a: 255 };
const C_PANEL: Color = Color { r: 0x1d, g: 0x1d, b: 0x2a, a: 255 };
const C_PANEL2: Color = Color { r: 0x28, g: 0x28, b: 0x38, a: 255 };
const C_LINE: Color = Color { r: 0x3a, g: 0x3a, b: 0x4e, a: 255 };
const C_SEL: Color = Color { r: 0x33, g: 0x33, b: 0x48, a: 255 };
const C_TEXT: Color = Color { r: 0xec, g: 0xea, b: 0xf2, a: 255 };
const C_DIM: Color = Color { r: 0x9d, g: 0x9a, b: 0xb0, a: 255 };
const C_ACC: Color = Color { r: 0xff, g: 0x6a, b: 0x1f, a: 255 };
const C_OK: Color = Color { r: 0x4f, g: 0xd8, b: 0x8a, a: 255 };
const C_ERR: Color = Color { r: 0xe8, g: 0x5a, b: 0x4f, a: 255 };

fn fit_text(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut cur = 0usize;
    for ch in s.chars() {
        cur += ch.len_utf8();
        if cur > max { break; }
        out.push(ch);
    }
    out
}

fn fit_name(s: &str, max: usize) -> String {
    if s.len() <= max { return s.to_string(); }
    let mut i = s.rfind('/').or(s.rfind("\\")).unwrap_or(0);
    if i > 0 { i += 1; }
    let tail = &s[i..];
    if tail.len() <= max { return tail.to_string(); }
    let mut out = String::new();
    let mut cur = 0usize;
    for ch in tail.chars() {
        cur += ch.len_utf8();
        if cur > max - 3 { break; }
        out.push(ch);
    }
    format!("../{}", out)
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn fmt_size(n: u64) -> String {
    if n < 1024 { format!("{} B", n) }
    else if n < 1024 * 1024 { format!("{:.0} KB", n as f64 / 1024.0) }
    else { format!("{:.1} MB", n as f64 / (1024.0 * 1024.0)) }
}

// ---------------- HTTP (ureq: TLS + redirect following) ----------------

fn http_get(url: &str) -> Result<Vec<u8>, String> {
    match ureq::get(url).call() {
        Ok(r) => {
            let mut body = Vec::new();
            r.into_reader().read_to_end(&mut body).map_err(|_| "read fail".to_string())?;
            Ok(body)
        }
        Err(e) => Err(e.to_string()),
    }
}

#[derive(Clone)]
struct SearchResult {
    title: String,
    description: String,
    filename: String,
    size: u64,
    date: String,
    url: String,
}

fn do_search(query: &str) -> Result<Vec<SearchResult>, String> {
    let url = format!(
        "https://www.doomworld.com/idgames/api/api.php?action=search&query={}&out=json",
        url_encode(query)
    );
    let body = http_get(&url)?;
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "bad json".to_string())?;
    let mut out = Vec::new();
    if let Some(file_val) = v.get("content").and_then(|c| c.get("file")) {
        // the API returns `file` as an object when there is exactly one hit,
        // and as an array for multiple hits; normalize both to a list
        let files: Vec<serde_json::Value> = match file_val {
            serde_json::Value::Array(items) => items.clone(),
            other => vec![other.clone()],
        };
        for f in files {
            let title = f.get("title").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let filename = f.get("filename").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let dir = f.get("dir").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let size = f.get("size").and_then(|t| t.as_u64()).unwrap_or(0);
            let date = f.get("date").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let description = f.get("description").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let mut desc = description.replace('\n', " ");
            while desc.contains("  ") { desc = desc.replace("  ", " "); }
            let url = format!("https://www.doomworld.com/idgames/{}{}", dir, filename);
            out.push(SearchResult {
                title,
                description: fit_text(&desc, 90),
                filename,
                size,
                date,
                url,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_hit_search() {
        // poogers resolves to exactly one file -> API returns an object, not an array
        let res = do_search("poogers").unwrap();
        assert!(res.iter().any(|r| r.title.to_uppercase().contains("POOGERS")));
    }

    #[test]
    fn multi_hit_search() {
        let res = do_search("blood").unwrap();
        assert!(res.len() > 1);
    }
}

// ---------------- download progress shared state ----------------

#[derive(Clone)]
struct DlProg {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    state: Arc<AtomicU8>, // 0 idle 1 running 2 done 3 error 4 extracted 5 extract-failed
}

impl DlProg {
    fn new() -> Self {
        DlProg {
            done: Arc::new(AtomicU64::new(0)),
            total: Arc::new(AtomicU64::new(0)),
            state: Arc::new(AtomicU8::new(0)),
        }
    }
}

fn spawn_download(prog: DlProg, url: String, alt: String, dest: PathBuf) {
    let (done, total, state) = (prog.done.clone(), prog.total.clone(), prog.state.clone());
    std::thread::spawn(move || {
        state.store(1, Ordering::SeqCst);
        let mut r = download_to(&url, &dest, &done, &total);
        if r.is_err() {
            // doomworld sits behind a Cloudflare JS challenge for non-browser
            // clients (403 "Just a moment...") -- retry via the gamers.org
            // mirror, which serves /pub/idgames/ files challenge-free.
            done.store(0, Ordering::SeqCst);
            total.store(0, Ordering::SeqCst);
            r = download_to(&alt, &dest, &done, &total);
        }
        match r {
            Ok(()) => match extract_archive(&dest) {
                Ok(Extracted::Files) => {
                    // the folder replaced the archive -- prune it
                    let _ = fs::remove_file(&dest);
                    state.store(4, Ordering::SeqCst);
                }
                Ok(Extracted::Kept) => state.store(2, Ordering::SeqCst),
                // extraction failed: archive stays on disk, user can inspect it
                Err(_) => state.store(5, Ordering::SeqCst),
            },
            Err(_) => state.store(3, Ordering::SeqCst),
        }
    });
}

enum Extracted { Files, Kept }

/// Archives are unpacked into a folder named after the archive next to it
/// (wads\\<stem>\\) so the original can be pruned afterwards. pk3/pk7 are
/// native containers GZDoom consumes directly -- left untouched.
fn extract_archive(archive: &Path) -> Result<Extracted, ()> {
    let ext = archive.extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "zip" | "rar" | "7z" | "tar" | "gz" | "tgz") {
        return Ok(Extracted::Kept);
    }
    let stem = archive.file_stem().map(|s| s.to_string_lossy().to_string()).ok_or(())?;
    let dir = archive.with_file_name(stem);
    fs::create_dir_all(&dir).map_err(|_| ())?;
    if ext == "zip" {
        zip_extract(archive, &dir).map_err(|_| ())?;
    } else {
        // system tar.exe is bsdtar/libarchive: reads 7z, rar, rar5, tar, gz
        let ok = std::process::Command::new("tar")
            .arg("-xf").arg(archive).arg("-C").arg(&dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok { return Err(()); }
    }
    Ok(Extracted::Files)
}

/// zip extraction with a zip-slip guard: entries are sanitized (no drive
/// letters, no absolute paths, no parent-dir escapes) before writing.
fn zip_extract(archive: &Path, dir: &Path) -> std::io::Result<()> {
    let mut ar = zip::ZipArchive::new(fs::File::open(archive)?)?;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i)?;
        let raw = f.name().replace('\\', "/");
        if raw.contains(':') { continue; }
        let parts: Vec<&str> = raw.split('/')
            .filter(|p| !p.is_empty() && *p != "." && *p != "..")
            .collect();
        if parts.is_empty() { continue; }
        let target = dir.join(parts.join("/"));
        if raw.ends_with('/') {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(p) = target.parent() { fs::create_dir_all(p)?; }
        let mut out = fs::File::create(&target)?;
        std::io::copy(&mut f, &mut out)?;
    }
    Ok(())
}

fn download_to(url: &str, dest: &Path, done: &AtomicU64, total: &AtomicU64) -> Result<(), String> {
    let resp = match ureq::get(url).call() {
        Ok(r) => r,
        Err(e) => return Err(e.to_string()),
    };
    total.store(
        resp.header("content-length").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0),
        Ordering::SeqCst,
    );
    let mut file = fs::File::create(dest).map_err(|_| "create fail".to_string())?;
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 65536];
    let mut written: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|_| "read fail".to_string())?;
        if n == 0 { break; }
        file.write_all(&buf[..n]).map_err(|_| "write fail".to_string())?;
        written += n as u64;
        done.store(written, Ordering::SeqCst);
    }
    Ok(())
}

// ---------------- config ----------------

fn cfg_path() -> PathBuf {
    // Flatpak/AppImage mounts are read-only, so on Linux prefer the XDG config dir.
    #[cfg(target_os = "linux")]
    {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        let cfg = dir.join("bpdl").join("bpdl.cfg");
        // one-time migrations: old XDG dir, then the old exe-relative cfg
        if !cfg.is_file() {
            let old = dir.join("doom-launcher").join("launcher.cfg");
            if old.is_file() {
                let _ = fs::create_dir_all(dir.join("bpdl"));
                let _ = fs::copy(&old, &cfg);
            }
        }
        if !cfg.is_file() {
            if let Ok(exe) = std::env::current_exe() {
                let old = exe.with_file_name("launcher.cfg");
                if old.is_file() {
                    let _ = fs::create_dir_all(dir.join("bpdl"));
                    let _ = fs::copy(&old, &cfg);
                }
            }
        }
        return cfg;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let exe = std::env::current_exe().unwrap_or(PathBuf::from("bpdl.exe"));
        exe.with_file_name("bpdl.cfg")
    }
}

struct Config {
    iwad: Option<PathBuf>,
    client: Option<PathBuf>,
    wad_folder: PathBuf,
    pwads: Vec<PathBuf>,
    last_tab: u8,
    last_dir: PathBuf,
    complevel: i32,
    args: String,
}

impl Config {
    fn default_wad_folder() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            PathBuf::from(r"C:\games\doom\wads")
        }

        #[cfg(not(target_os = "windows"))]
        {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("doom")
                .join("wads")
        }
    }

    fn default_last_dir() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            PathBuf::from("C:\\")
        }

        #[cfg(not(target_os = "windows"))]
        {
            Config::default_wad_folder()
        }
    }

    fn load() -> Self {
        let mut def = Config {
            iwad: None,
            client: None,
            wad_folder: Config::default_wad_folder(),
            pwads: Vec::new(),
            last_tab: 0,
            last_dir: Config::default_last_dir(),
            complevel: COMP_NONE,
            args: String::new(),
        };
        // cfg_path() resolves XDG (Linux) or exe-relative (Windows); legacy
        // next-to-exe names from older builds are still honoured.
        let mut p = cfg_path();
        if !p.is_file() {
            let exe = std::env::current_exe().unwrap_or(PathBuf::from("bpdl.exe"));
            let a = exe.with_file_name("launcher.cfg");
            let t = exe.with_file_name("launcher.toml");
            if a.is_file() { p = a; } else if t.is_file() { p = t; }
        }
        if let Ok(s) = fs::read_to_string(&p) {
            for line in s.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k {
                        "iwad" => def.iwad = Some(PathBuf::from(v)),
                        "client" => def.client = Some(PathBuf::from(v)),
                        "wadfolder" => def.wad_folder = PathBuf::from(v),
                        "pwads" => def.pwads = v.split('|').filter(|s| !s.is_empty()).map(PathBuf::from).collect(),
                        "lasttab" => def.last_tab = v.parse().unwrap_or(0),
                        "lastdir" => def.last_dir = PathBuf::from(v),
                        "complevel" => def.complevel = v.trim().parse().unwrap_or(COMP_NONE),
                        "args" => def.args = v.trim().to_string(),
                        _ => {}
                    }
                }
            }
        }
        def
    }
    fn save(path: &PathBuf, cfg: &Self) {
        let mut s = String::new();
        if let Some(i) = &cfg.iwad { s.push_str(&format!("iwad={}\n", i.display())); }
        if let Some(c) = &cfg.client { s.push_str(&format!("client={}\n", c.display())); }
        s.push_str(&format!("wadfolder={}\n", cfg.wad_folder.display()));
        if !cfg.pwads.is_empty() {
            let joined: Vec<String> = cfg.pwads.iter().map(|p| p.display().to_string()).collect();
            s.push_str(&format!("pwads={}\n", joined.join("|")));
        }
        s.push_str(&format!("lasttab={}\n", cfg.last_tab));
        s.push_str(&format!("lastdir={}\n", cfg.last_dir.display()));
        s.push_str(&format!("complevel={}\n", cfg.complevel));
        s.push_str(&format!("args={}\n", cfg.args));
        if let Some(p) = path.parent() { let _ = fs::create_dir_all(p); } let _ = fs::write(path, s);
    }
}

// ---------------- app state ----------------

#[derive(Clone, Copy, PartialEq)]
enum Tab { Games, Download, Settings }

#[derive(Clone, Copy, PartialEq)]
enum Screen { Main, Browse, Keyboard }

#[derive(Clone, Copy, PartialEq)]
enum KbTarget { Search, Args }

#[derive(Clone, Copy, PartialEq)]
enum Slot { Iwad, PwAdd, Client, WadFolder }

/// doom complevels, per the doomwiki source-port parameter table (the flag
/// is -complevel: PrBoom, PrBoom+, DSDA-Doom, Woof, Nugget, Cherry all take it).
/// COMP_NONE is the launcher's own sentinel: select it and no flag is passed.
const COMPLEVELS: &[(i32, &str)] = &[
    (-1, "ALL FEATURES"),
    (0, "DEFAULT"),
    (1, "VANILLA DOOM"),
    (2, "DOOM2 / 1.9"),
    (3, "ULTIMATE DOOM"),
    (4, "FINAL DOOM"),
    (5, "DOSDOOM"),
    (6, "TASDOOM"),
    (7, "BOOM 7"),
    (8, "BOOM 8"),
    (9, "BOOM 9"),
    (10, "LXDOOM"),
    (11, "MBF"),
    (12, "PRBOOM 12"),
    (13, "PRBOOM 13"),
    (14, "PRBOOM 14"),
    (15, "PRBOOM 15"),
    (16, "PRBOOM 16"),
    (17, "PRBOOM 17"),
    (21, "MBF21"),
];
const COMP_NONE: i32 = -2;

#[derive(Clone, PartialEq)]
enum Hit {
    TabGames, TabDownload, TabSettings, Play, Quit,
    SlotIwad, SlotPwAdd, SlotClient, SlotWadFolder, SlotPw(usize), SlotPwDel(usize),
    SearchBtn, SearchBar, DlRow(usize), Key(char), KeySp, KeyBk, KeyShift, KeyDone,
    SetComp(i32), CompMenu, CompClose, SlotArgs,
    BDir(PathBuf), BFile(PathBuf), BUp, BSelect,
}

struct BrowseState {
    slot: Slot,
    dir: PathBuf,
    sel: usize,
    bscroll: usize,
    entries: Vec<PathBuf>,
    dirs: Vec<bool>,
}

struct App {
    tab: Tab,
    screen: Screen,
    sel: usize,          // games row / download row
    res_sel: usize,
    kb: usize,
    scroll: usize,
    quit: bool,
    sdrag: f32,
    cfg_path: PathBuf,
    iwad: Option<PathBuf>,
    pwads: Vec<PathBuf>,
    client: Option<PathBuf>,
    wad_folder: PathBuf,
    last_dir: PathBuf,
    query: String,
    results: Vec<SearchResult>,
    status: String,
    status_ok: bool,
    browse: Option<BrowseState>,
    kbd_shift: bool,
    dl: DlProg,
    dl_file: String,
    complevel: i32,
    args: String,
    comp_menu: bool,
    comp_sel: usize,
    comp_scroll: usize,
    kb_target: KbTarget,
    hits: Vec<(Rect, Hit)>,
    texcache: HashMap<u64, sdl2::render::Texture<'static>>,
    fonts: Vec<Font<'static, 'static>>,
    ctrls: Vec<GameController>,
    nav_dir: (i32, i32),
    repl_pw: Option<usize>,
    xw: Option<usize>,    // Some(i): the X button on PWAD row i holds focus (gamepad)
    ctrl_pa: Vec<bool>,
    sc: f32,
    sox: i32,
    soy: i32,
    drag: Option<(i32, i32)>, // start y, last y
    finger: Option<i64>,
    mouse_down: bool,
}

// ---------------- draw ----------------

struct Gr {
    label: String,
    value: String,
    hit: Hit,
    dim: bool,
}

impl App {
    fn new(fonts: Vec<Font<'static, 'static>>, ctrls: Vec<GameController>) -> Self {
        let cfg = Config::load();
        App {
            tab: match cfg.last_tab { 1 => Tab::Download, 2 => Tab::Settings, _ => Tab::Games },
            screen: Screen::Main,
            sel: 0, res_sel: 0, scroll: 0, kb: 0,
            iwad: cfg.iwad,
            pwads: cfg.pwads,
            client: cfg.client,
            wad_folder: cfg.wad_folder,
            last_dir: cfg.last_dir,
            query: String::new(),
            results: Vec::new(),
            status: "READY".to_string(),
            status_ok: true,
            browse: None,
            kbd_shift: false,
            dl: DlProg::new(),
            dl_file: String::new(),
            complevel: cfg.complevel,
            args: cfg.args,
            comp_menu: false,
            comp_sel: 0,
            comp_scroll: 0,
            kb_target: KbTarget::Search,
            hits: Vec::new(),
            texcache: HashMap::new(),
            fonts,
            ctrls,
            ctrl_pa: Vec::new(),
            nav_dir: (0, 0),
            repl_pw: None, xw: None,
            sc: 1.0, sox: 0, soy: 0,
            drag: None, finger: None, mouse_down: false,
            quit: false, sdrag: 0.0, cfg_path: cfg_path(),
        }
    }

    fn game_rows(&self) -> Vec<Gr> {
        let mut rows = Vec::new();
        let iw = self.iwad.as_ref().map(|p| p.display().to_string()).unwrap_or("<none>".into());
        rows.push(Gr { label: "IWAD".into(), value: iw, hit: Hit::SlotIwad, dim: self.iwad.is_none() });
        for (i, p) in self.pwads.iter().enumerate() {
            rows.push(Gr { label: "PWAD".into(), value: p.display().to_string(), hit: Hit::SlotPw(i), dim: false });
        }
        rows.push(Gr { label: "".into(), value: "+  ADD PWAD".into(), hit: Hit::SlotPwAdd, dim: false });
        let cl = self.client.as_ref().map(|p| p.display().to_string()).unwrap_or("<none>".into());
        rows.push(Gr { label: "CLIENT".into(), value: cl, hit: Hit::SlotClient, dim: self.client.is_none() });
        rows.push(Gr { label: "WAD FOLDER".into(), value: self.wad_folder.display().to_string(), hit: Hit::SlotWadFolder, dim: false });
        rows
    }

    fn settings_rows(&self) -> Vec<Gr> {
        let mut rows = Vec::new();
        let cur = match COMPLEVELS.iter().find(|(v, _)| *v == self.complevel) {
            Some((_, n)) => format!("{} ({})", self.complevel, n),
            None if self.complevel == COMP_NONE => "NONE".to_string(),
            None => format!("({})", self.complevel),
        };
        rows.push(Gr { label: "COMPLEVEL".to_string(), value: format!("{}  [LIST]", cur), hit: Hit::CompMenu, dim: false });
        let a = self.args.clone();
        rows.push(Gr { label: "CUSTOM ARGS".to_string(), value: if a.is_empty() { "<EMPTY> - TAP TO EDIT".to_string() } else { a }, hit: Hit::SlotArgs, dim: self.args.is_empty() });
        rows
    }

    /// complevel dropdown popup items: CANCEL, NONE, then every level
    fn comp_items(&self) -> Vec<(Hit, String, String)> {
        let mut v = vec![(Hit::CompClose, "..".to_string(), "CANCEL".to_string())];
        v.push((Hit::SetComp(COMP_NONE), "NONE".to_string(), "NO ARGUMENT".to_string()));
        for (val, name) in COMPLEVELS { v.push((Hit::SetComp(*val), val.to_string(), (*name).to_string())); }
        v
    }

    fn fr(&mut self, c: &mut Canvas<Window>, x: i32, y: i32, w: i32, h: i32, col: Color) {
        let rx = (x as f32 * self.sc + self.sox as f32) as i32;
        let ry = (y as f32 * self.sc + self.soy as f32) as i32;
        let rw = (w as f32 * self.sc) as i32;
        let rh = (h as f32 * self.sc) as i32;
        c.set_draw_color(col);
        let _ = c.fill_rect(Rect::new(rx, ry, rw as u32, rh as u32));
    }

    fn dt(&mut self, c: &mut Canvas<Window>, x: i32, y: i32, s: &str, fi: usize, col: Color) -> (i32, i32) {
        if s.is_empty() { return (0, 0); }
        let paint = !(x == 0 && y == 0);
        if self.fonts.is_empty() { return (0, 0); }
        let font = &self.fonts[fi.min(self.fonts.len() - 1)];
        let creator = c.texture_creator();
        let mut total_w: i32 = 0;
        let mut x = x;
        for ch in s.chars() {
            let key = (ch as u64).wrapping_mul(0x9e3779b97b4d)
                ^ ((fi as u64) << 40)
                ^ ((col.r as u64) << 20) ^ ((col.g as u64) << 10) ^ (col.b as u64);
            if !self.texcache.contains_key(&key) {
                let t = match font.render_char(ch).solid(col) {
                    Ok(surf) => match creator.create_texture_from_surface(surf) {
                        Ok(t) => t,
                        Err(_) => return (total_w, font.height()),
                    },
                    Err(_) => return (total_w, font.height()),
                };
                let t = unsafe { std::mem::transmute::<_, sdl2::render::Texture<'static>>(t) };
                if self.texcache.len() > 900 { self.texcache.clear(); }
                self.texcache.insert(key, t);
            }
            let tex = &self.texcache[&key];
            let (gw, gh) = font.size_of_char(ch).map(|(w, h)| (w as i32, h as i32)).unwrap_or((0, 0));
            let dx = (x as f32 * self.sc + self.sox as f32) as i32;
            let dy = (y as f32 * self.sc + self.soy as f32) as i32;
            let dwx = (gw as f32 * self.sc) as i32;
            let dwy = (gh as f32 * self.sc) as i32;
            if paint {
                if c.copy(tex, None, Some(Rect::new(dx, dy, dwx as u32, dwy as u32))).is_err() {
                    self.texcache.remove(&key);
                }
            }
            let adv = font.size_of_char(ch).map(|(w, _)| w as i32).unwrap_or(gw as i32);
            total_w += adv;
            x += adv;
        }
        (total_w, font.height())
    }

    fn draw_title(&mut self, c: &mut Canvas<Window>) {
        self.fr(c, 0, 0, W, 48, C_PANEL);
        self.fr(c, 0, 47, W, 1, C_LINE);
        // shrink the title (26 -> 22 -> 18pt) until it clears the tab zone at 326
        let mut tfi = 0;
        let mut tw0 = self.dt(c, 0, 0, "BIG PICTURE DOOM", 0, C_ACC).0;
        if tw0 > 296 { tw0 = self.dt(c, 0, 0, "BIG PICTURE DOOM", 1, C_ACC).0; tfi = 1; }
        if tw0 > 296 { self.dt(c, 0, 0, "BIG PICTURE DOOM", 2, C_ACC); tfi = 2; }
        self.dt(c, 20, 12, "BIG PICTURE DOOM", tfi, C_ACC);
        let sel_g = self.tab == Tab::Games;
        let sel_d = self.tab == Tab::Download;
        let sel_s = self.tab == Tab::Settings;
        // DooM runs wide — drop to the 15pt face when DOWNLOAD can't fit its box
        let tabfi = if self.dt(c, 0, 0, "DOWNLOAD", 2, C_TEXT).0 > 136 { 3 } else { 2 };
        self.fr(c, 326, 8, 148, 32, if sel_g { C_SEL } else { C_PANEL2 });
        self.fr(c, 484, 8, 148, 32, if sel_d { C_SEL } else { C_PANEL2 });
        self.fr(c, 642, 8, 148, 32, if sel_s { C_SEL } else { C_PANEL2 });
        let (tw, _) = self.dt(c, 0, 0, "GAMES", tabfi, C_TEXT);
        self.dt(c, 326 + (148 - tw) / 2, 15, "GAMES", tabfi, if sel_g { C_TEXT } else { C_DIM });
        let (tw2, _) = self.dt(c, 0, 0, "DOWNLOAD", tabfi, C_TEXT);
        self.dt(c, 484 + (148 - tw2) / 2, 15, "DOWNLOAD", tabfi, if sel_d { C_TEXT } else { C_DIM });
        let (tw3, _) = self.dt(c, 0, 0, "SETTINGS", tabfi, C_TEXT);
        self.dt(c, 642 + (148 - tw3) / 2, 15, "SETTINGS", tabfi, if sel_s { C_TEXT } else { C_DIM });
        self.hits.push((Rect::new(326, 8, 148, 32), Hit::TabGames));
        self.hits.push((Rect::new(484, 8, 148, 32), Hit::TabDownload));
        self.hits.push((Rect::new(642, 8, 148, 32), Hit::TabSettings));
    }

    fn draw_games(&mut self, c: &mut Canvas<Window>) {
        self.draw_title(c);
        let rows = self.game_rows();
        let vis = 9;
        if self.sel < self.scroll { self.scroll = self.sel; }
        if self.sel >= self.scroll + vis { self.scroll = self.sel - vis + 1; }
        for i in self.scroll..rows.len().min(self.scroll + vis) {
            let y = 58 + (i as i32 - self.scroll as i32) * ROW_H;
            let r = &rows[i];
            let sel = self.sel == i;
            if sel { self.fr(c, 8, y, 784, 50, C_SEL); }
            self.fr(c, 8, y + 49, 784, 1, C_LINE);
            if sel { self.fr(c, 8, y, 4, 50, C_ACC); }
            let lc = if sel { C_TEXT } else if r.dim { C_DIM } else { C_TEXT };
            let ty = y + 12;
            self.dt(c, 24, ty, &r.label, 3, lc);
            let vc = if r.hit == Hit::SlotPwAdd { C_ACC } else if sel { C_TEXT } else { C_TEXT };
            self.dt(c, 210, ty, &fit_name(&r.value, 38), 3, vc);
            self.hits.push((Rect::new(8, y, 784, 50), r.hit.clone()));
            if let Hit::SlotPw(pi) = r.hit {
                // focused X: RIGHT on the row (gamepad) parks the selection here,
                // then A removes the PWAD
                let xon = self.xw == Some(pi);
                self.fr(c, 720, y, 72, 50, if xon { C_TEXT } else { C_PANEL2 });
                let (xgw, _) = self.dt(c, 0, 0, "X", 3, if xon { C_BG } else { C_TEXT });
                self.dt(c, 720 + (72 - xgw) / 2, ty, "X", 3, if xon { C_BG } else { C_TEXT });
                // pushed last: click() resolves hits in reverse, so the X wins over the row rect
                self.hits.push((Rect::new(720, y, 72, 50), Hit::SlotPwDel(pi)));
            }
        }
        // footer: PLAY + status
        self.fr(c, 0, 544, W, 56, C_PANEL);
        self.fr(c, 0, 544, W, 1, C_LINE);
        if self.sel == rows.len() { self.fr(c, 12, 548, 218, 46, C_TEXT); }
        self.fr(c, 16, 552, 210, 38, C_ACC);
        let (pw, _) = self.dt(c, 0, 0, "PLAY", 2, C_BG);
        self.dt(c, 16 + (210 - pw) / 2, 560, "PLAY", 2, C_BG);
        self.hits.push((Rect::new(16, 552, 210, 38), Hit::Play));
        // QUIT (red, right side)
        if self.sel == rows.len() + 1 { self.fr(c, 632, 548, 156, 46, C_TEXT); }
        self.fr(c, 636, 552, 148, 38, C_ERR);
        let (qw, _) = self.dt(c, 0, 0, "QUIT", 2, C_BG);
        self.dt(c, 636 + (148 - qw) / 2, 560, "QUIT", 2, C_BG);
        self.hits.push((Rect::new(636, 552, 148, 38), Hit::Quit));
        let st = self.status.clone();
        let stc = if self.status_ok { C_OK } else { C_ERR };
        self.dt(c, 246, 562, &fit_text(&st, 28), 3, stc);
    }

    fn draw_download(&mut self, c: &mut Canvas<Window>) {
        self.draw_title(c);
        // search bar
        if self.sel >= self.results.len() + 1 { self.fr(c, 12, 54, 560, 52, C_TEXT); }
        self.fr(c, 16, 58, 552, 44, C_PANEL2);
        self.fr(c, 16, 101, 552, 1, C_LINE);
        let q = if self.query.is_empty() { "search idgames...".to_string() } else { self.query.clone() };
        self.dt(c, 26, 70, &fit_text(&q, 40), 3, if self.query.is_empty() { C_DIM } else { C_TEXT });
        self.fr(c, 582, 58, 202, 44, C_ACC);
        let (sw, _) = self.dt(c, 0, 0, "SEARCH", 2, C_BG);
        self.dt(c, 582 + (202 - sw) / 2, 70, "SEARCH", 2, C_BG);
        self.hits.push((Rect::new(582, 58, 202, 44), Hit::SearchBtn));
        self.hits.push((Rect::new(16, 58, 552, 44), Hit::SearchBar));
        // results
        let vis = 8;
        if self.res_sel < self.scroll { self.scroll = self.res_sel; }
        if self.res_sel >= self.scroll + vis { self.scroll = self.res_sel - vis + 1; }
        for i in self.scroll..self.results.len().min(self.scroll + vis) {
            let y = 112 + (i as i32 - self.scroll as i32) * ROW_H;
            let r = self.results[i].clone();
            let sel = self.res_sel == i;
            if sel { self.fr(c, 8, y, 784, 50, C_SEL); }
            self.fr(c, 8, y + 49, 784, 1, C_LINE);
            if sel { self.fr(c, 8, y, 4, 50, C_ACC); }
            let title = if r.title.is_empty() { &r.filename } else { &r.title };
            let mut t = title.clone();
            if t.is_empty() { t = r.filename.clone(); }
            self.dt(c, 24, y + 6, &fit_name(&t, 48), 3, C_TEXT);
            let mut right = String::new();
            right.push_str(&fmt_size(r.size));
            if !r.date.is_empty() { right.push_str(&format!("  {}", r.date)); }
            let (rw2, _) = self.dt(c, 0, 0, &right, 3, C_DIM);
            self.dt(c, 776 - rw2, y + 6, &right, 3, C_DIM);
            self.dt(c, 24, y + 28, &fit_text(&r.description, 58), 3, C_DIM);
            self.hits.push((Rect::new(8, y, 784, 50), Hit::DlRow(i)));
        }
        if self.results.is_empty() {
            self.dt(c, 24, 140, "SEARCH IDGAMES, TAP A RESULT TO DOWNLOAD", 3, C_DIM);
        }
        // footer: search button + progress
        self.fr(c, 0, 544, W, 56, C_PANEL);
        self.fr(c, 0, 544, W, 1, C_LINE);
        if self.sel >= self.results.len() { self.fr(c, 12, 548, 218, 46, C_TEXT); }
        self.fr(c, 16, 552, 210, 38, C_ACC);
        let (gw, _) = self.dt(c, 0, 0, "SEARCH", 2, C_BG);
        self.dt(c, 16 + (210 - gw) / 2, 560, "SEARCH", 2, C_BG);
        self.hits.push((Rect::new(16, 552, 210, 38), Hit::SearchBtn));
        self.fr(c, 240, 556, 544, 30, C_PANEL2);
        let st = self.dl.state.load(Ordering::SeqCst);
        let done = self.dl.done.load(Ordering::SeqCst);
        let total = self.dl.total.load(Ordering::SeqCst);
        if st == 1 {
            let frac = if total > 0 { (done * 544 / total).min(544) } else { 200 };
            self.fr(c, 240, 556, frac as i32, 30, C_ACC);
        } else if st == 2 || st == 4 {
            self.fr(c, 240, 556, 544, 30, C_OK);
        } else if st == 3 || st == 5 {
            self.fr(c, 240, 556, 544, 30, C_ERR);
        }
        let label = match st {
            1 => format!("{}  {} / {}", fit_text(&self.dl_file, 26), fmt_size(done), fmt_size(total)),
            2 => format!("SAVED  {}", self.dl_file),
            3 => "DOWNLOAD FAILED".to_string(),
            4 => {
                let base = self.dl_file.rsplit_once('.').map(|(s, _)| s).unwrap_or(&self.dl_file);
                format!("EXTRACTED  {}\\", base)
            }
            5 => "EXTRACT FAILED".to_string(),
            _ => "IDLE".to_string(),
        };
        let (lw, _) = self.dt(c, 0, 0, &label, 3, if st == 0 { C_DIM } else { if st == 1 { C_TEXT } else { C_BG } });
        self.dt(c, 240 + (544 - lw) / 2, 563, &label, 3, if st == 1 { C_TEXT } else if st == 0 { C_DIM } else { C_BG });
    }

    fn draw_settings(&mut self, c: &mut Canvas<Window>) {
        self.draw_title(c);
        let rows = self.settings_rows();
        let vis = 9;
        if self.sel < self.scroll { self.scroll = self.sel; }
        if self.sel >= self.scroll + vis { self.scroll = self.sel - vis + 1; }
        for i in self.scroll..rows.len().min(self.scroll + vis) {
            let y = 58 + (i as i32 - self.scroll as i32) * ROW_H;
            let r = &rows[i];
            let sel = self.sel == i;
            if sel { self.fr(c, 8, y, 784, 50, C_SEL); }
            self.fr(c, 8, y + 49, 784, 1, C_LINE);
            if sel { self.fr(c, 8, y, 4, 50, C_ACC); }
            let lc = if r.dim { C_DIM } else { C_TEXT };
            let ty = y + 12;
            self.dt(c, 24, ty, &r.label, 3, lc);
            self.dt(c, 210, ty, &fit_name(&r.value, 38), 3, if sel { C_TEXT } else if r.dim { C_DIM } else { C_TEXT });
            self.hits.push((Rect::new(8, y, 784, 50), r.hit.clone()));
        }
        // complevel dropdown popup overlay
        if self.comp_menu {
            let items = self.comp_items();
            let vis = 9;
            if self.comp_sel < self.comp_scroll { self.comp_scroll = self.comp_sel; }
            if self.comp_sel >= self.comp_scroll + vis { self.comp_scroll = self.comp_sel - vis + 1; }
            for i in self.comp_scroll..items.len().min(self.comp_scroll + vis) {
                let y = 58 + (i as i32 - self.comp_scroll as i32) * ROW_H;
                let sel = self.comp_sel == i;
                let (hit, label, value) = items[i].clone();
                self.fr(c, 8, y, 784, 50, C_BG);
                if sel { self.fr(c, 8, y, 784, 50, C_SEL); }
                self.fr(c, 8, y + 49, 784, 1, C_LINE);
                if sel { self.fr(c, 8, y, 4, 50, C_ACC); }
                let lc = if i == 0 { C_DIM } else { C_TEXT };
                self.dt(c, 24, y + 12, &label, 3, lc);
                self.dt(c, 210, y + 12, &fit_name(&value, 38), 3, if sel { C_TEXT } else { lc });
                self.hits.push((Rect::new(8, y, 784, 50), hit));
            }
        }
        // footer: hint + status
        self.fr(c, 0, 544, W, 56, C_PANEL);
        self.fr(c, 0, 544, W, 1, C_LINE);
        self.dt(c, 16, 560, if self.comp_menu { "MOVE: UP/DN" } else { "L/R: TABS" }, 2, C_DIM);
        let st = self.status.clone();
        let stc = if self.status_ok { C_OK } else { C_ERR };
        self.dt(c, 246, 562, &fit_text(&st, 28), 3, stc);
    }

    fn draw_browser(&mut self, c: &mut Canvas<Window>) {
        let (bsel, bscroll) = (self.browse.as_ref().unwrap().sel, self.browse.as_ref().unwrap().bscroll);
        let dir = self.browse.as_ref().unwrap().dir.clone();
        let n = self.browse.as_ref().unwrap().entries.len() + 1;
        let vis = 9;
        if bsel < bscroll { self.browse.as_mut().unwrap().bscroll = bsel; }
        if bsel >= bscroll + vis { self.browse.as_mut().unwrap().bscroll = bsel - vis + 1; }
        // path bar
        self.fr(c, 0, 0, W, 56, C_PANEL);
        self.fr(c, 0, 55, W, 1, C_LINE);
        self.dt(c, 16, 18, &fit_name(&dir.display().to_string(), 55), 3, C_TEXT);
        for i in bscroll..n.min(bscroll + vis) {
            let y = 60 + ((i - bscroll) as i32) * ROW_H;
            let sel = bsel == i;
            if sel { self.fr(c, 8, y, 784, 50, C_SEL); }
            self.fr(c, 8, y + 49, 784, 1, C_LINE);
            if sel { self.fr(c, 8, y, 4, 50, C_ACC); }
            if i == 0 {
                self.dt(c, 48, y + 12, "..", 3, C_ACC);
                self.hits.push((Rect::new(8, y, 784, 50), Hit::BUp));
            } else {
                let p = self.browse.as_ref().unwrap().entries[i - 1].clone();
                let isdir = self.browse.as_ref().unwrap().dirs[i - 1];
                if isdir {
                    self.fr(c, 26, y + 18, 20, 13, C_ACC);
                    self.fr(c, 26, y + 14, 12, 6, C_ACC);
                } else {
                    self.fr(c, 27, y + 15, 16, 21, C_LINE);
                }
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.dt(c, 56, y + 12, &fit_text(&name, 50), 3, if isdir { C_TEXT } else { C_TEXT });
                let hit = if isdir { Hit::BDir(p.clone()) } else { Hit::BFile(p.clone()) };
                self.hits.push((Rect::new(8, y, 784, 50), hit));
            }
        }
        self.fr(c, 0, 544, W, 56, C_PANEL);
        self.fr(c, 0, 544, W, 1, C_LINE);
        let slot = self.browse.as_ref().unwrap().slot;
        if slot == Slot::WadFolder {
            // controls list for the folder picker: A dives, START picks the open folder
            self.dt(c, 16, 552, "A: ENTER FOLDER   B: UP", 3, C_DIM);
            self.dt(c, 16, 574, "START: SELECT THIS FOLDER", 3, C_TEXT);
            self.fr(c, 508, 550, 276, 42, C_TEXT);
            self.fr(c, 512, 554, 268, 34, C_ACC);
            let (bw, _) = self.dt(c, 0, 0, "SELECT FOLDER", 2, C_BG);
            self.dt(c, 512 + (268 - bw) / 2, 560, "SELECT FOLDER", 2, C_BG);
            self.hits.push((Rect::new(508, 550, 276, 42), Hit::BSelect));
        } else {
            let hint = match slot { Slot::Iwad => "A: OPEN / SELECT IWAD   B: UP",
                Slot::PwAdd => "A: ADD PWAD   B: UP",
                _ => "A: OPEN / SELECT   B: UP" };
            self.dt(c, 16, 562, hint, 3, C_DIM);
        }
    }

    fn draw_keyboard(&mut self, c: &mut Canvas<Window>) {
        self.fr(c, 0, 0, W, H, C_BG);
        let (klabel, kcur) = match self.kb_target {
            KbTarget::Search => ("QUERY", self.query.clone()),
            KbTarget::Args => ("CUSTOM ARGS", self.args.clone()),
        };
        self.dt(c, 24, 220, klabel, 3, C_DIM);
        let q = if kcur.is_empty() { "_".to_string() } else { kcur };
        self.fr(c, 16, 244, 768, 44, C_PANEL2);
        self.dt(c, 26, 256, &fit_text(&q, 52), 3, C_TEXT);
        let rows: [&[&str]; 5] = [
            &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
            &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
            &["a", "s", "d", "f", "g", "h", "j", "k", "l", "-"],
            &["z", "x", "c", "v", "b", "n", "m", ",", ".", "'"],
            &["", "", "", "", "", "", "", "", "", ""],
        ];
        let shift = self.kbd_shift;
        for r in 0..4 {
            let y = 320 + r * 56;
            for k in 0..10 {
                let x = 16 + k * 77;
                if (r * 10 + k) as usize == self.kb { self.fr(c, x - 4, y - 4, 82, 60, C_TEXT); }
                self.fr(c, x, y, 74, 52, C_PANEL2);
                let mut ch = rows[r as usize][k as usize].to_string();
                if shift { ch = ch.to_uppercase(); }
                let (w, _) = self.dt(c, 0, 0, &ch, 2, C_TEXT);
                self.dt(c, x + (74 - w) / 2, y + 16, &ch, 2, C_TEXT);
                self.hits.push((Rect::new(x, y, 74, 52), Hit::Key(ch.chars().next().unwrap())));
            }
        }
        // row 4: shift / space / backspace / done
        let row4: [(&str, i32, i32, Hit); 4] = [
            (if shift { "SHIFT" } else { "SHIFT" }, 16, 130, Hit::KeyShift),
            ("SPACE", 154, 170, Hit::KeySp),
            ("BKSP", 332, 130, Hit::KeyBk),
            ("DONE", 470, 314, Hit::KeyDone),
        ];
        let y4 = 320 + 4 * 56;
        let mut i4 = 0usize;
        for (label, x, w, hit) in row4 {
            if 40 + i4 == self.kb { self.fr(c, x - 4, y4 - 4, w + 8, 60, C_TEXT); }
            self.fr(c, x, y4, w, 52, if hit == Hit::KeyDone { C_ACC } else { C_PANEL2 });
            let (tw, _) = self.dt(c, 0, 0, label, 2, if hit == Hit::KeyDone { C_BG } else { C_TEXT });
            self.dt(c, x + (w - tw) / 2, y4 + 16, label, 2, if hit == Hit::KeyDone { C_BG } else { C_TEXT });
            self.hits.push((Rect::new(x, y4, w as u32, 52), hit));
            i4 += 1;
        }
        self.dt(c, 24, 300, &format!("{}", if shift { "UPPER" } else { "lower" }), 3, C_DIM);
    }

    fn draw(&mut self, c: &mut Canvas<Window>) {
        let (ow, oh) = canvas_size(c);
        self.sc = ((ow as f32 / W as f32).min(oh as f32 / H as f32)).max(0.001);
        self.sox = ((ow as f32 - W as f32 * self.sc) / 2.0) as i32;
        self.soy = ((oh as f32 - H as f32 * self.sc) / 2.0) as i32;
        self.hits.clear();
        c.set_draw_color(C_BG);
        let _ = c.fill_rect(Rect::new(0, 0, ow, oh));
        match self.screen {
            Screen::Main => {
                if self.tab == Tab::Games { self.draw_games(c); }
                else if self.tab == Tab::Download { self.draw_download(c); }
                else { self.draw_settings(c); }
            }
            Screen::Browse => self.draw_browser(c),
            Screen::Keyboard => self.draw_keyboard(c),
        }
        c.present();
    }
}

fn canvas_size(c: &mut Canvas<Window>) -> (u32, u32) {
    match c.output_size() {
        Ok((w, h)) => (w, h),
        Err(_) => (800, 600),
    }
}

// Native resolution of display 0 -- the desktop's own mode (what SDL reports
// before any fullscreen mode switch). The window is created at this size so it
// always matches the machine's display; the 800x600 design space is then
// letterbox-scaled onto it (aspect preserved, centred). Fallback: 1280x800,
// the 16:10 panel the Steam Deck / Bazzite uses.
fn desktop_resolution() -> (i32, i32) {
    let mut m: sdl2::sys::SDL_DisplayMode = unsafe { std::mem::zeroed() };
    if unsafe { sdl2::sys::SDL_GetDesktopDisplayMode(0, &mut m) } == 0 && m.w > 0 && m.h > 0 {
        (m.w, m.h)
    } else {
        (1280, 800)
    }
}

// ---------------- actions ----------------

impl App {
    fn set_status(&mut self, msg: &str, ok: bool) {
        self.status = msg.to_string();
        self.status_ok = ok;
    }

    fn save_cfg(&mut self) {
        Config::save(&self.cfg_path, &Config {
            iwad: self.iwad.clone(),
            pwads: self.pwads.clone(),
            client: self.client.clone(),
            wad_folder: self.wad_folder.clone(),
            last_dir: self.last_dir.clone(),
            last_tab: match self.tab { Tab::Games => 0, Tab::Download => 1, Tab::Settings => 2 },
            complevel: self.complevel,
            args: self.args.clone(),
        });
    }

    fn apply_hit(&mut self, hit: &Hit) {
        match hit.clone() {
            Hit::TabGames => { self.tab = Tab::Games; self.screen = Screen::Main; self.save_cfg(); }
            Hit::TabDownload => { self.tab = Tab::Download; self.screen = Screen::Main; self.save_cfg(); }
            Hit::TabSettings => { self.tab = Tab::Settings; self.screen = Screen::Main; self.save_cfg(); }
            Hit::Play => self.launch(),
            Hit::Quit => { self.quit = true; }
            Hit::SlotIwad => self.open_browser(Slot::Iwad),
            Hit::SlotClient => self.open_browser(Slot::Client),
            Hit::SlotWadFolder => self.open_browser(Slot::WadFolder),
            Hit::SlotPwAdd => { self.repl_pw = None; self.open_browser(Slot::PwAdd); }
            Hit::SlotPw(i) => { self.repl_pw = Some(i); self.open_browser(Slot::PwAdd); }
            Hit::SlotPwDel(i) => {
                if i < self.pwads.len() { self.pwads.remove(i); }
                self.xw = None;
                if self.sel as usize >= self.pwads.len() + 4 { self.sel = (self.pwads.len() + 4).max(0); }
                self.save_cfg();
                self.set_status("PWAD REMOVED", true);
            }
            Hit::SearchBtn => self.run_search(),
            Hit::SearchBar => { self.kb = 0; self.kb_target = KbTarget::Search; self.screen = Screen::Keyboard; }
            Hit::SlotArgs => { self.kb = 0; self.kb_target = KbTarget::Args; self.screen = Screen::Keyboard; }
            Hit::SetComp(v) => { self.complevel = v; self.save_cfg(); self.comp_menu = false; self.set_status(&format!("COMPLEVEL {}", v), true); }
            Hit::CompMenu => {
                self.comp_menu = true;
                let items = self.comp_items();
                self.comp_sel = items.iter().position(|it| matches!(it.0, Hit::SetComp(v) if v == self.complevel)).unwrap_or(1);
                self.comp_scroll = self.comp_sel.min(1);
            }
            Hit::CompClose => { self.comp_menu = false; }
            Hit::DlRow(i) => { self.res_sel = i; self.download_row(i); }
            Hit::BUp => self.b_up(),
            Hit::BDir(p) => {
                // a directory row always dives, even in WadFolder mode — which
                // folder becomes the target is decided by START / the footer button
                self.browse.as_mut().unwrap().dir = p.clone();
                self.browse.as_mut().unwrap().sel = 0;
                self.reload_browser();
            }
            Hit::BSelect => {
                // START (or the footer button): the folder currently open becomes the target
                if self.browse.as_ref().unwrap().slot == Slot::WadFolder {
                    let d = self.browse.as_ref().unwrap().dir.clone();
                    self.select_file(&d, None);
                }
            }
            Hit::BFile(p) => self.select_file(&p, None),
            Hit::Key(c) => {
                let up = c.to_uppercase().next().unwrap();
                match self.kb_target {
                    KbTarget::Search => if self.kbd_shift { self.query.push(up); } else { self.query.push(c); },
                    KbTarget::Args => if self.kbd_shift { self.args.push(up); } else { self.args.push(c); },
                }
                self.kbd_shift = false;
            }
            Hit::KeySp => match self.kb_target {
                KbTarget::Search => self.query.push(' '),
                KbTarget::Args => self.args.push(' '),
            },
            Hit::KeyBk => match self.kb_target {
                KbTarget::Search => { self.query.pop(); }
                KbTarget::Args => { self.args.pop(); }
            },
            Hit::KeyShift => self.kbd_shift = !self.kbd_shift,
            Hit::KeyDone => {
                self.screen = Screen::Main;
                match self.kb_target {
                    KbTarget::Search => { self.tab = Tab::Download; self.save_cfg(); self.run_search(); }
                    KbTarget::Args => { self.save_cfg(); self.set_status("ARGS SAVED", true); }
                }
            }
        }
    }

    fn select_file(&mut self, p: &Path, _x: Option<usize>) {
        let slot = self.browse.as_ref().unwrap().slot;
        match slot {
            Slot::Iwad => self.iwad = Some(p.to_path_buf()),
            Slot::Client => self.client = Some(p.to_path_buf()),
            Slot::WadFolder => self.wad_folder = p.to_path_buf(),
            Slot::PwAdd => {
                if let Some(r) = self.repl_pw { if r < self.pwads.len() { self.pwads[r] = p.to_path_buf(); } else { self.pwads.push(p.to_path_buf()); } }
                else { self.pwads.push(p.to_path_buf()); }
            }
        }
        self.screen = Screen::Main;
        self.repl_pw = None;
        self.save_cfg();
        self.set_status(&format!("SET: {}", file_name(p).to_uppercase()), true);
    }

    fn open_browser(&mut self, slot: Slot) {
        let start = match slot {
            Slot::Iwad => self.iwad.as_ref().and_then(|p| p.parent().map(|x| x.to_path_buf())).unwrap_or(self.last_dir.clone()),
            Slot::Client => self.client.as_ref().and_then(|p| p.parent().map(|x| x.to_path_buf())).unwrap_or(self.last_dir.clone()),
            // open the folder picker inside the current target when it exists
            Slot::WadFolder => if self.wad_folder.is_dir() { self.wad_folder.clone() } else { self.last_dir.clone() },
            Slot::PwAdd => self.last_dir.clone(),
        };
        let mut b = BrowseState { slot, dir: start, entries: Vec::new(), dirs: Vec::new(), sel: 0, bscroll: 0 };
        self.reload_into(&mut b);
        self.browse = Some(b);
        self.screen = Screen::Browse;
    }

    fn reload_browser(&mut self) {
        let b = self.browse.as_ref().unwrap();
        let (dir, slot) = (b.dir.clone(), b.slot);
        let mut nb = BrowseState { slot, dir, entries: Vec::new(), dirs: Vec::new(), sel: 0, bscroll: 0 };
        self.reload_into(&mut nb);
        self.browse = Some(nb);
    }

    fn reload_into(&self, b: &mut BrowseState) {
        let exts: &[&str] = match b.slot {
            Slot::Iwad => &["wad"],
            Slot::PwAdd => &["wad", "pk3", "pk7", "zip", "7z"],
            // Windows clients are always .exe; Linux clients are extensionless
            // ELF binaries or .AppImage files, so on Linux list every file.
            Slot::Client if cfg!(windows) => &["exe"],
            Slot::Client => &[],
            Slot::WadFolder => &[],
        };
        let only_dirs = b.slot == Slot::WadFolder;
        let mut items: Vec<(PathBuf, bool)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&b.dir) {
            for e in rd.flatten() {
                let p = e.path();
                let isdir = p.is_dir();
                if isdir {
                    items.push((p, true));
                } else if only_dirs {
                } else {
                    let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if exts.is_empty() || exts.contains(&ext.as_str()) {
                        items.push((p, false));
                    }
                }
            }
        }
        items.sort_by(|a, b| {
            let an = a.0.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let bn = b.0.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !a.1 && !b.1 { an.cmp(&bn) } else { std::cmp::Ordering::Equal }
        });
        // dirs first, then files
        items.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.file_name().unwrap().to_string_lossy().to_lowercase().cmp(&b.0.file_name().unwrap().to_string_lossy().to_lowercase())));
        b.entries = items.iter().map(|(p, _)| p.clone()).collect();
        b.dirs = items.iter().map(|(_, d)| *d).collect();
        let _ = exts;
        let _ = only_dirs;
    }

    fn b_up(&mut self) {
        let dir = self.browse.as_ref().unwrap().dir.clone();
        match dir.parent() {
            Some(p) if p != dir => { self.browse.as_mut().unwrap().dir = p.to_path_buf(); self.reload_browser(); self.browse.as_mut().unwrap().sel = 0; }
            _ => self.browse_close(),
        }
    }

    fn browse_close(&mut self) {
        self.screen = Screen::Main;
        self.browse = None;
        self.fix_sel();
    }

    fn fix_sel(&mut self) {
        let n = match self.screen {
            Screen::Main => match self.tab {
                Tab::Games => self.game_rows().len(),
                Tab::Download => self.results.len(),
                Tab::Settings => self.settings_rows().len(),
            },
            _ => 0,
        };
        if n == 0 { self.sel = 0; } else { self.sel = self.sel.clamp(0, n - 1); }
    }

    fn tab_cycle(&mut self, dir: i32) {
        // L1/R1 are the only way to change tabs from the main screens.
        self.tab = match (self.tab, dir >= 0) {
            (Tab::Games, true) => Tab::Download,
            (Tab::Download, true) => Tab::Settings,
            (Tab::Settings, true) => Tab::Games,
            (Tab::Games, false) => Tab::Settings,
            (Tab::Download, false) => Tab::Games,
            (Tab::Settings, false) => Tab::Download,
        };
        self.screen = Screen::Main;
        self.save_cfg();
        self.fix_sel();
    }

    fn run_search(&mut self) {
        let q = self.query.trim().to_string();
        if q.is_empty() { self.set_status("ENTER SEARCH TEXT", false); return; }
        match do_search(&q) {
            Ok(res) => {
                let n = res.len();
                self.results = res;
                self.sel = 0;
                self.res_sel = 0;
                self.scroll = 0;
                self.screen = Screen::Main;
                self.tab = Tab::Download;
                self.save_cfg();
                self.set_status(&format!("{} RESULTS", n), true);
            }
            Err(e) => self.set_status(&format!("SEARCH: {}", e.to_uppercase()), false),
        }
    }

    fn download_row(&mut self, i: usize) {
        let r = self.results[i].clone();
        let fname = if r.filename.is_empty() {
            r.url.rsplit('/').next().unwrap_or("file.zip").to_string()
        } else { r.filename.clone() };
        let fname = fname.replace('/', "_");
        let dest = self.wad_folder.join(&fname);
        if let Err(e) = std::fs::create_dir_all(&self.wad_folder) { self.set_status(&format!("MKDIR: {}", e), false); }
        self.dl_file = fname;
        let alt = r.url.replace("https://www.doomworld.com/idgames/", "https://www.gamers.org/pub/idgames/");
        spawn_download(self.dl.clone(), r.url, alt, dest);
    }

    /// DSDA-DOOM parses its command line back-to-front and keeps only the LAST
    /// `-file` ("Warning: ignoring duplicate argument"), so every patch file has
    /// to ride on ONE `-file`: `-file a.wad b.wad c.wad`. Every other engine
    /// (GZDoom, UZDoom, Woof, PrBoom+) takes one `-file` per patch.
    fn multi_file_client(exe: &str) -> bool {
        // match on the exe name only, so a full path or a bare name both work
        file_name(std::path::Path::new(exe)).to_lowercase().contains("dsda")
    }

    fn launch(&mut self) {
        let c = match &self.client { Some(c) => c.clone(), None => { self.set_status("SELECT A CLIENT EXE", false); return; } };
        let w = match &self.iwad { Some(w) => w.clone(), None => { self.set_status("SELECT AN IWAD", false); return; } };
        let mut cmd = Command::new(&c);
        cmd.arg("-iwad").arg(&w);
        if !self.pwads.is_empty() {
            if Self::multi_file_client(&file_name(&c)) {
                // DSDA-DOOM: one -file, every patch after it (it drops duplicates)
                cmd.arg("-file");
                for p in &self.pwads { cmd.arg(p); }
            } else {
                // GZDoom / UZDoom / Woof / PrBoom+: one -file per patch
                for p in &self.pwads { cmd.arg("-file").arg(p); }
            }
        }
        if self.complevel != COMP_NONE {
            cmd.arg("-complevel").arg(self.complevel.to_string());
        }
        for a in self.args.split_whitespace() { cmd.arg(a); }
        if let Some(cwd) = c.parent() { cmd.current_dir(cwd); }
        match cmd.spawn() {
            Ok(_) => self.set_status(&format!("LAUNCHING {}", file_name(&c).to_uppercase()), true),
            Err(e) => self.set_status(&format!("LAUNCH: {}", e.to_string().to_uppercase()), false),
        }
    }


// ---------------- nav ----------------

    fn nav_move(&mut self, dx: i32, dy: i32) {
        match self.screen {
            Screen::Browse => {
                if dy != 0 {
                    let n = self.browse.as_ref().unwrap().entries.len() + 1;
                    let s = self.browse.as_ref().unwrap().sel as i32 + dy;
                    self.browse.as_mut().unwrap().sel = s.clamp(0, n as i32 - 1) as usize;
                }
            }
            Screen::Main => {
                let n = if self.tab == Tab::Games { self.game_rows().len() } else if self.tab == Tab::Download { self.results.len() } else { self.settings_rows().len() };
                // Games: PLAY (left) / QUIT (right) and Download: search bar (left) / SEARCH button (right)
                // sit side by side, so left/right hops between the two. Any other row ignores horizontal
                // input: tab switching on the main screens is L1/R1 only.
                let on_pair = self.tab != Tab::Settings && (self.sel == n || self.sel == n + 1);
                if dx != 0 && self.tab == Tab::Games {
                    // RIGHT on a PWAD row parks the selection on that row's X button
                    // (A then removes it); LEFT steps back off the X
                    let rows = self.game_rows();
                    if let Some(Gr { hit: Hit::SlotPw(i), .. }) = rows.get(self.sel) {
                        if dx > 0 { self.xw = Some(*i); } else { self.xw = None; }
                    } else if dx != 0 && on_pair {
                        // not a PWAD row: PLAY (n) <-> QUIT (n+1) on Games, search bar
                        // (n) <-> SEARCH (n+1) on Download. Both sit in the footer, so a
                        // single left/right tap hops between the two buttons.
                        let s = if self.sel == n { n + 1 } else { n };
                        self.sel = s;
                        if self.tab == Tab::Download { self.res_sel = s; }
                    }
                } else if dx != 0 && on_pair {
                    let s = if self.sel == n { n + 1 } else { n };
                    self.sel = s;
                    if self.tab == Tab::Download { self.res_sel = s; }
                }
                // vertical nav (list rows, complevel dropdown, ring wrap)
                if dy != 0 {
                    self.xw = None; // moving between rows drops any X focus
                    if self.tab == Tab::Settings && self.comp_menu {
                        // complevel dropdown: walk the popup list
                        let n = self.comp_items().len();
                        let s = self.comp_sel as i32 + dy;
                        self.comp_sel = s.clamp(0, n as i32 - 1) as usize;
                        if self.comp_sel < self.comp_scroll { self.comp_scroll = self.comp_sel; }
                        if self.comp_sel >= self.comp_scroll + 9 { self.comp_scroll = self.comp_sel - 8; }
                    } else if self.tab == Tab::Settings {
                        // plain list: no PLAY/QUIT row, clamp at the ends
                        let n = self.settings_rows().len();
                        if n > 0 {
                            let s = self.sel as i32 + dy;
                            self.sel = s.clamp(0, n as i32 - 1) as usize;
                        }
                    } else {
                        let n = if self.tab == Tab::Games { self.game_rows().len() } else { self.results.len() };
                        // Games: sel == n is PLAY, n+1 is QUIT. Download: n is SEARCH, n+1 is the search bar. Ring wraps.
                        let max = n as i32 + 1;
                        let mut s = self.sel as i32 + dy;
                        if s > max { s = 0; } else if s < 0 { s = max; }
                        if self.tab == Tab::Games { self.sel = s as usize; } else { self.res_sel = s as usize; self.sel = s as usize; }
                    }
                }
            }
            Screen::Keyboard => {
                let n = 44;
                let mut i = self.kb as i32 + dy * 10 + dx;
                i = ((i % n) + n) % n;
                self.kb = i as usize;
            }
        }
    }

    fn act_sel(&mut self) {
        match self.screen {
            Screen::Main => {
                if self.tab == Tab::Settings {
                    if self.comp_menu {
                        let items = self.comp_items();
                        if let Some(it) = items.get(self.comp_sel) { let h = it.0.clone(); self.apply_hit(&h); }
                    } else {
                        let rows = self.settings_rows();
                        if let Some(g) = rows.get(self.sel) { let h = g.hit.clone(); self.apply_hit(&h); }
                    }
                } else if self.tab == Tab::Games {
                    let rows = self.game_rows();
                    if let Some(i) = self.xw {
                        // X focused on a PWAD row: A removes that PWAD
                        self.xw = None;
                        self.apply_hit(&Hit::SlotPwDel(i));
                    } else if self.sel > rows.len() { self.quit = true; }
                    else if self.sel == rows.len() { self.launch(); }
                    else if let Some(g) = rows.get(self.sel) { let h = g.hit.clone(); self.apply_hit(&h); }
                } else {
                    if self.sel >= self.results.len() + 1 { self.kb = 0; self.kb_target = KbTarget::Search; self.screen = Screen::Keyboard; }
                    else if self.sel >= self.results.len() { self.run_search(); }
                    else if !self.results.is_empty() { let i = self.res_sel.clamp(0, self.results.len() - 1); self.download_row(i); }
                }
            }
            Screen::Browse => {
                let b = self.browse.as_ref().unwrap();
                if b.entries.is_empty() && b.sel == 0 { return; }
                if b.sel == 0 { self.b_up(); return; }
                let (p, isdir) = {
                    let b = self.browse.as_ref().unwrap();
                    let idx = b.sel - 1;
                    (b.entries[idx].clone(), b.dirs[idx])
                };
                if isdir {
                    // A dives into folders in every mode (WadFolder included); START
                    // picks the open folder as the target
                    self.browse.as_mut().unwrap().dir = p;
                    self.reload_browser();
                    self.browse.as_mut().unwrap().sel = 0;
                } else {
                    self.select_file(&p, None);
                }
            }
            Screen::Keyboard => {
                let idx = self.kb;
                if idx < 40 {
                    let rows: [&[&str]; 5] = [
                        &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
                        &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
                        &["a", "s", "d", "f", "g", "h", "j", "k", "l", "-"],
                        &["z", "x", "c", "v", "b", "n", "m", ",", ".", "'"],
                        &["", "", "", "", "", "", "", "", "", ""],
                    ];
                    let ch = rows[idx / 10][idx % 10];
                    if !ch.is_empty() {
                        let mut kc = ch.to_string();
                        if self.kbd_shift { kc = kc.to_uppercase(); }
                        self.apply_hit(&Hit::Key(kc.chars().next().unwrap()));
                    }
                } else {
                    let hit = match idx - 40 {
                        0 => Hit::KeyShift,
                        1 => Hit::KeySp,
                        2 => Hit::KeyBk,
                        _ => Hit::KeyDone,
                    };
                    self.apply_hit(&hit);
                }
            }
        }
    }

    fn press_start(&mut self) {
        // START: in the wad-folder browser it picks the open folder as the target
        let wf = self.screen == Screen::Browse
            && self.browse.as_ref().map(|b| b.slot == Slot::WadFolder).unwrap_or(false);
        if wf { self.apply_hit(&Hit::BSelect); }
    }

    fn back(&mut self) {
        match self.screen {
            Screen::Browse => {
                let dir = self.browse.as_ref().unwrap().dir.clone();
                match dir.parent() {
                    Some(p) if p != dir => { self.browse.as_mut().unwrap().dir = p.to_path_buf(); self.reload_browser(); self.browse.as_mut().unwrap().sel = 0; }
                    _ => self.browse_close(),
                }
            }
            Screen::Keyboard => { self.screen = Screen::Main; }
            // B must NOT close the app from the main screen anymore — the QUIT button does
            Screen::Main => { if self.comp_menu { self.comp_menu = false; } }
        }
    }

    fn click(&mut self, x: i32, y: i32) {
        let mut found: Option<Hit> = None;
        for (r, h) in self.hits.iter().rev() {
            if x >= r.x() && x < r.x() + r.width() as i32 && y >= r.y() && y < r.y() + r.height() as i32 {
                found = Some(h.clone());
                break;
            }
        }
        if let Some(h) = found { self.apply_hit(&h); }
    }

    fn to_logical(&self, x: i32, y: i32) -> (i32, i32) {
        let lx = ((x as f32 - self.sox as f32) / self.sc) as i32;
        let ly = ((y as f32 - self.soy as f32) / self.sc) as i32;
        (lx, ly)
    }

    fn scroll_drag(&mut self, dy: i32) {
        self.sdrag += dy as f32 / ROW_H as f32;
        if self.sdrag.abs() >= 1.0 {
            let n = self.sdrag as i32;
            self.scroll = self.scroll.wrapping_sub(n as usize);
            if let Some(b) = &mut self.browse { b.bscroll = b.bscroll.wrapping_sub(n as usize); }
            self.sdrag -= n as f32;
            self.clamp_scrolls();
        }
    }

    fn clamp_scrolls(&mut self) {
        let gvis = 9usize;
        let gn = match self.tab {
            Tab::Games => self.game_rows().len(),
            Tab::Download => self.results.len(),
            Tab::Settings => self.settings_rows().len(),
        };
        let gmax = gn.saturating_sub(gvis);
        self.scroll = self.scroll.clamp(0, gmax);
        let bn = self.browse.as_ref().map(|b| b.entries.len() + 1).unwrap_or(0);
        let bmax = bn.saturating_sub(gvis);
        if let Some(b) = &mut self.browse { b.bscroll = b.bscroll.clamp(0, bmax); }
    }

    fn scroll_by(&mut self, d: i32) {
        self.scroll = self.scroll.wrapping_add(d as usize);
        if let Some(b) = &mut self.browse { b.bscroll = b.bscroll.wrapping_add(d as usize); }
        self.clamp_scrolls();
    }
}

// ---------------- main ----------------

fn main() {
    let mut exe_dir = std::env::current_exe().unwrap_or_default().parent().unwrap_or(&std::path::Path::new(".")).to_path_buf();
    let mut shot: Option<String> = None;
    {
        let args: Vec<String> = std::env::args().collect();
        for i in 0..args.len() {
            if args[i] == "--shot" { if let Some(p) = args.get(i + 1) { shot = Some(p.clone()); } }
        }
        if exe_dir.as_path().to_string_lossy() == ".." { exe_dir = PathBuf::from("."); }
    }
    let dbg = std::env::var_os("BPDL_DEBUG").is_some();
    macro_rules! trace {
        ($($a:tt)*) => { if dbg { eprintln!("[bpdl] {}", format_args!($($a)*)); } };
    }
    trace!("start, exe_dir={}", exe_dir.display());
    // ---- pick a video driver (auto-detect X11 vs Wayland) ------------------
    // SDL's default probe order can land on either the native Wayland driver or
    // X11 (XWayland on a Wayland desktop). On some setups one of the two hangs
    // or produces a window that never appears. So we probe which backends are
    // reachable and hand SDL a driver-priority list, letting Wayland *and* X11
    // both work:
    //   * an explicit SDL_VIDEODRIVER env var always wins (manual override);
    //   * otherwise prefer Wayland when WAYLAND_DISPLAY is set, then X11 when
    //     DISPLAY is set; whichever backends are present are kept in order.
    // SDL2's SDL_VIDEODRIVER hint accepts a comma-separated list and tries each
    // in order until one works, so listing both makes either display server
    // work without the user having to force one. We only inject the list when
    // the user hasn't already set SDL_VIDEODRIVER, so a manual override survives.
    fn env_is_set(k: &str) -> bool { std::env::var_os(k).map(|v| !v.is_empty()).unwrap_or(false) }
    fn cur_driver() -> String {
        unsafe {
            let p = sdl2::sys::SDL_GetCurrentVideoDriver();
            if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p as *const _).to_string_lossy().into_owned() }
        }
    }
    let forced = std::env::var_os("SDL_VIDEODRIVER");
    if let Some(f) = &forced {
        trace!("video driver forced to {:?}", f);
    } else if cfg!(unix) {
        // Only Linux/Unix have x11/wayland to choose between. On Windows,
        // forcing "x11,wayland" would make SDL refuse to load the native
        // windows driver ("x11,wayland not available").
        let have_wayland = env_is_set("WAYLAND_DISPLAY");
        let have_x11 = env_is_set("DISPLAY");
        // Build the priority list: wayland first on a Wayland session, else
        // x11 first; always include the other as a fallback.
        let order = if have_wayland { "wayland,x11" }
                    else if have_x11 { "x11,wayland" }
                    else { "x11,wayland" };
        std::env::set_var("SDL_VIDEODRIVER", order);
    }
    let sdl = sdl2::init().expect("sdl init");
    trace!("sdl init ok, driver={}", cur_driver());
    let drv = cur_driver();
    if drv == "dummy" {
        eprintln!("[bpdl] WARNING: video driver is 'dummy' -- no window will appear.");
        eprintln!("[bpdl]   run from desktop mode, or set DISPLAY / WAYLAND_DISPLAY,");
        eprintln!("[bpdl]   or force one: SDL_VIDEODRIVER=x11|wayland");
    }
    let ttf = sdl2::ttf::init().expect("ttf init");
    trace!("ttf init ok");
    let video = match sdl.video() {
        Ok(v) => v,
        Err(err) => {
            // None of the drivers in SDL_VIDEODRIVER could open a display.
            // Dump the session context so this is diagnosable from the message
            // alone -- a Wayland session whose Wayland driver couldn't connect
            // used to panic with nothing pointing at the cause (Bazzite /
            // Steam Deck handhelds hit this when only one driver compiled).
            let sdl_err = unsafe {
                let p = sdl2::sys::SDL_GetError();
                if p.is_null() { String::new() }
                else { std::ffi::CStr::from_ptr(p as *const _).to_string_lossy().into_owned() }
            };
            eprintln!("[bpdl] ERROR: no usable video driver: {}", err);
            eprintln!("[bpdl]   SDL_GetError: {}", sdl_err);
            eprintln!("[bpdl]   SDL_VIDEODRIVER={:?} (driver list; a user override wins)",
                std::env::var_os("SDL_VIDEODRIVER"));
            eprintln!("[bpdl]   WAYLAND_DISPLAY={:?}  DISPLAY={:?}",
                std::env::var_os("WAYLAND_DISPLAY"), std::env::var_os("DISPLAY"));
            eprintln!("[bpdl]   XDG_SESSION_TYPE={:?}  XDG_RUNTIME_DIR={:?}",
                std::env::var_os("XDG_SESSION_TYPE"), std::env::var_os("XDG_RUNTIME_DIR"));
            eprintln!("[bpdl]   hints: run from desktop mode, or force one: SDL_VIDEODRIVER=x11|wayland");
            panic!("video: {} not available", err);
        }
    };
    let (nw, nh) = desktop_resolution();
    trace!("display 0 native: {}x{}", nw, nh);
    let window = match video
        .window("Big Picture Doom Launcher", nw as u32, nh as u32)
        .fullscreen_desktop()
        .build()
    {
        Ok(w) => w,
        Err(e) => {
            // Compositor refused the fullscreen surface (odd mode / aspect
            // ratio) -- retry as a plain window at the display's resolution.
            trace!("fullscreen_desktop refused ({:?}) -> windowed {}x{}", e, nw, nh);
            video.window("Big Picture Doom Launcher", nw as u32, nh as u32)
                .build().expect("window")
        }
    };
    let raw_win = window.raw();
    let mut canvas = window.into_canvas().build().expect("canvas");

    let mut fonts: Vec<Font<'static, 'static>> = Vec::new();
    for sz in [26u16, 22, 18, 15] {
        match RWops::from_bytes(EMBEDDED_FONT).and_then(|rw| ttf.load_font_from_rwops(rw, sz)) {
            Ok(f) => { let g: Font<'static, 'static> = unsafe { std::mem::transmute(f) }; fonts.push(g); }
            Err(e) => { trace!("embedded font load failed size {}: {}", sz, e); }
        }
    }
    if fonts.is_empty() {
        let mut candidates: Vec<PathBuf> = vec![exe_dir.join("font.ttf")];
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf"));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\arial.ttf"));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\verdana.ttf"));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\bahnschrift.ttf"));
        candidates.push(PathBuf::from(r"C:\Windows\Fonts\calibri.ttf"));
        candidates.push(PathBuf::from("/mnt/c/Windows/Fonts/segoeui.ttf"));
        candidates.push(PathBuf::from("/mnt/c/Windows/Fonts/arial.ttf"));
        candidates.push(PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"));
        candidates.push(PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"));
        candidates.push(PathBuf::from("/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"));
        for c in &candidates {
            if c.is_file() {
                for sz in [26u16, 22, 18, 15] {
                    if let Ok(f) = ttf.load_font(c, sz) { let g: Font<'static, 'static> = unsafe { std::mem::transmute(f) }; fonts.push(g); }
                }
                if !fonts.is_empty() { break; }
            }
        }
    }
    trace!("fonts: {} loaded", fonts.len());

    let mut ctrls: Vec<GameController> = Vec::new();
    if let Ok(gsub) = sdl.game_controller() {
        for i in 0..8u32 {
            if let Ok(gc) = gsub.open(i) { ctrls.push(gc); }
        }
    }
    trace!("controllers: {} open", ctrls.len());

    // App::new already set cfg_path via cfg_path(): XDG dir on Linux,
    // exe-relative on Windows (migrating an old launcher.cfg on first run).
    let mut app = App::new(fonts, ctrls);
    let cfg = Config::load();
    app.iwad = cfg.iwad;
    app.pwads = cfg.pwads;
    app.client = cfg.client;
    app.wad_folder = cfg.wad_folder;
    app.last_dir = cfg.last_dir;
    trace!("config ok, iwad={:?}", app.iwad);
    // screenshot-test hooks: BPDL_DEMO=x focuses a PWAD's X button,
    // BPDL_DEMO=folder opens the wad-folder browser, BPDL_DEMO=client the client browser
    match std::env::var("BPDL_DEMO").unwrap_or_default().as_str() {
        "x" => { if app.pwads.is_empty() { app.pwads.push(PathBuf::from("demo_pwad.pk3")); } app.sel = 1; app.xw = Some(0); }
        "nav" => {
            // land on PLAY, then hop right onto QUIT so the shot shows that highlight
            let n = app.game_rows().len();
            app.sel = n + 1;
        }
        "folder" => { app.wad_folder = PathBuf::from("."); app.open_browser(Slot::WadFolder); }
        "client" => { app.open_browser(Slot::Client); }
        _ => {},
    }
    // BPDL_SHOT: where --shot saves its BMP when given no path (and lets the
    // launcher quit right after, so a scripted run needs no click on QUIT).
    let mut shot: Option<String> = shot;
    let mut shot_exit = false;
    if shot.is_none() {
        if let Some(p) = std::env::var_os("BPDL_SHOT") {
            shot = Some(p.to_string_lossy().into_owned());
            shot_exit = true;
        }
    }

    let mut events = sdl.event_pump().expect("events");
    trace!("event pump ok, entering loop");
    let mut shot_done = shot.is_none();
    let mut shot_frames = 0u32;
    loop {
        let mut evs: Vec<Event> = Vec::new();
        while let Some(e) = events.poll_event() { evs.push(e); }
        for ev in evs {
            match ev {
                Event::MouseButtonDown { x, y, .. } => {
                    app.mouse_down = true;
                    app.drag = Some((y, y));
                    let (lx, ly) = app.to_logical(x, y);
                    app.click(lx, ly);
                }
                Event::MouseButtonUp { .. } => { app.mouse_down = false; app.drag = None; }
                Event::MouseMotion { x, y, .. } => {
                    if app.mouse_down {
                        if let Some((_, last)) = app.drag { let dy = y as i32 - last; app.drag = Some((last, y as i32)); app.scroll_drag(dy); }
                        let _ = (x, y);
                    }
                }
                Event::MouseWheel { y, .. } => { let d = y.signum(); app.scroll_by(-d); }
                Event::FingerDown { finger_id, x, y, .. } => {
                    app.finger = Some(finger_id);
                    app.drag = Some((y as i32, y as i32));
                    let (lx, ly) = app.to_logical(x as i32, y as i32);
                    app.click(lx, ly);
                }
                Event::FingerUp { .. } => { app.finger = None; app.drag = None; }
                Event::FingerMotion { x, y, .. } => {
                    if app.finger.is_some() {
                        if let Some((_, last)) = app.drag { let yi = y as i32; let dy = yi - last; app.drag = Some((last, yi)); app.scroll_drag(dy); }
                        let _ = (x, y);
                    }
                }
                Event::KeyDown { keycode, .. } => {
                    if let Some(k) = keycode {
                        match k {
                            Keycode::Up => app.nav_move(0, -1),
                            Keycode::Down => app.nav_move(0, 1),
                            Keycode::Return => app.act_sel(),
                            Keycode::Backspace => app.back(),
                            Keycode::Escape => { if app.screen == Screen::Main { app.quit = true; } else { app.back(); } }
                            Keycode::Left => app.nav_move(-1, 0),
                            Keycode::Right => app.nav_move(1, 0),
                            _ => {}
                        }
                    }
                }
                Event::TextInput { text, .. } => {
                    if app.screen == Screen::Keyboard { app.query.push_str(&text); }
                }
                _ => {}
            }
        }
        // controller nav
        while app.ctrl_pa.len() < app.ctrls.len() * 5 { app.ctrl_pa.push(false); }
        let mut nav: Option<(i32, i32)> = None;
        let mut a_edge = false;
        let mut b_edge = false;
        let mut start_edge = false;
        let mut l1_edge = false;
        let mut r1_edge = false;
        for ci in 0..app.ctrls.len() {
            let gc = &app.ctrls[ci];
            let lx = gc.axis(Axis::LeftX);
            let ly = gc.axis(Axis::LeftY);
            let mut nd = (0, 0);
            if lx.abs() > 9000 || gc.button(Button::DPadRight) { nd.0 = if lx > 0 || gc.button(Button::DPadRight) { 1 } else if lx < 0 || gc.button(Button::DPadLeft) { -1 } else { 0 }; }
            if ly.abs() > 9000 { nd.1 = if ly > 0 { 1 } else { -1 }; }
            if gc.button(Button::DPadLeft) { nd.0 = -1; }
            if gc.button(Button::DPadRight) { nd.0 = 1; }
            if gc.button(Button::DPadUp) { nd.1 = -1; }
            if gc.button(Button::DPadDown) { nd.1 = 1; }
            if nav.is_none() && nd != (0, 0) { nav = Some(nd); }
            let a = gc.button(Button::A);
            let b = gc.button(Button::B);
            let st = gc.button(Button::Start);
            let ls = gc.button(Button::LeftShoulder);
            let rs = gc.button(Button::RightShoulder);
            if a && !app.ctrl_pa[ci * 5] { a_edge = true; }
            if b && !app.ctrl_pa[ci * 5 + 1] { b_edge = true; }
            if st && !app.ctrl_pa[ci * 5 + 2] { start_edge = true; }
            if ls && !app.ctrl_pa[ci * 5 + 3] { l1_edge = true; }
            if rs && !app.ctrl_pa[ci * 5 + 4] { r1_edge = true; }
            app.ctrl_pa[ci * 5] = a;
            app.ctrl_pa[ci * 5 + 1] = b;
            app.ctrl_pa[ci * 5 + 2] = st;
            app.ctrl_pa[ci * 5 + 3] = ls;
            app.ctrl_pa[ci * 5 + 4] = rs;
        }
        if start_edge { app.press_start(); }
        if nav != Some(app.nav_dir) {
            app.nav_dir = nav.unwrap_or((0, 0));
            if let Some(n) = nav { app.nav_move(n.0, n.1); }
        }
        if a_edge { app.act_sel(); }
        if b_edge { app.back(); }
        if l1_edge { app.tab_cycle(-1); }
        if r1_edge { app.tab_cycle(1); }

        app.draw(&mut canvas);
        shot_frames += 1;
        if app.quit { break; }
        // Wayland/GL buffer flips are async: the renderer readback can land on
        // a buffer that was never drawn into (all zeros). Retry over several
        // frames until the shot has real content; give up after ~5s and keep
        // whatever we got.
        if !shot_done {
            if let Some(out) = &shot {
                if save_shot(raw_win, out) || shot_frames > 600 {
                    shot_done = true;
                    if shot_exit { break; }
                }
            }
        }
        let _ = std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

fn save_shot(raw: *mut sdl2::sys::SDL_Window, out: &str) -> bool {
    unsafe {
        let ren = sdl2::sys::SDL_GetRenderer(raw);
        if ren.is_null() { return false; }
        let mut ow = 0i32; let mut oh = 0i32;
        if sdl2::sys::SDL_GetRendererOutputSize(ren, &mut ow, &mut oh) != 0 { return false; }
        let w = ow as usize; let h = oh as usize;
        if w == 0 || h == 0 { return false; }
        let mut buf: Vec<u8> = vec![0u8; w * h * 4];
        let rc = sdl2::sys::SDL_RenderReadPixels(ren, std::ptr::null(), 372645892u32 /* ARGB8888 */, buf.as_mut_ptr() as *mut std::ffi::c_void, (w * 4) as i32);
        if rc != 0 { return false; }
        let mut data: Vec<u8> = Vec::with_capacity(w * h * 3 + 64);
        let mut yy = h as isize - 1;
        while yy >= 0 {
            let off = yy as usize * w * 4;
            for xx in 0..w {
                let p = &buf[off + xx * 4 .. off + xx * 4 + 4];
                data.push(p[0]); data.push(p[1]); data.push(p[2]);
            }
            yy -= 1;
        }
        let mut bmp: Vec<u8> = Vec::new();
        bmp.extend_from_slice(b"BM");
        let fsize = 54 + data.len();
        bmp.extend_from_slice(&(fsize as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(w as u32).to_le_bytes());
        bmp.extend_from_slice(&(h as u32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&(24u16).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&data);
        let _ = std::fs::write(out, bmp);
        // True only when the readback captured real (non-zero) pixels.
        !data.iter().all(|&b| b == 0)
    }
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}
