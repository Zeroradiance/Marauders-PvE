// Rust launcher for the Marauders-PvE offline start.
//
// Ports the scripts/pvemode.py `direct-run` launch path (inherited stdlib-Python tooling) to
// Rust per the repo's Rust-only-tooling rule. Mirrors the same config/bridge files and the same
// folder swaps, made in the launcher's own copy of the game (the Steam install is only read):
// recover -> pick save -> own copy -> stand-in -> offline folder
// (UE4SS + Mods copy, UE4SS.dll PE patch, pgos ini rewrite, GBE steamclient swap) -> umu-run
// launch -> wait -> restore folder + settle save.
//
// `second` is the co-op test's second copy (second.rs).
// Deliberately NOT ported (other lanes own them): steam-run (Steam's %command% path),
// install/status GUI, save creation. The stand-in backend spawn stays on the existing
// backend/nakama_standin.py entry point until the Rust server takes over port 7350 (backend lane,
// slice30) — the launcher itself is Rust.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pve_launcher::account;
use pve_launcher::gamecopy::{copy_source, ensure_copy, system_link, ADDED};
use pve_launcher::launchenv::{dll_overrides, game_env, parse_env_lines, realtime_trust, toggle_env, toggled, wine_path};
use pve_launcher::second;
use pve_launcher::player::player_id;
use pve_launcher::prefixreg::{needs_init, needs_update, point_steam_client, restore_steam_client, Previous};
use pve_launcher::steam::{find_game, library_folders, parse_manifest, SteamGame, EXE_REL};
const GAME_EXE: &str = "raidgame-win64-shipping.exe";
const STEAM_APPID: &str = "1789480";
const STANDIN_PORT: &str = "7350";
const STASH_H: i64 = 10;

const WINE_IMPORT_SWAPS: &[(&[u8], &[u8])] = &[
    (b"SetDefaultDllDirectories", b"GetCurrentProcess"),
    (b"AddDllDirectory", b"GetStdHandle"),
    (b"RemoveDllDirectory", b"GetCurrentProcess"),
];

struct App {
    root: PathBuf,
    log: fs::File,
}

fn hms() -> String {
    let s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn find_root() -> PathBuf {
    let mut seen: Vec<PathBuf> = Vec::new();
    for start in [env::current_exe().ok(), env::current_dir().ok()].into_iter().flatten() {
        let mut cur = Some(start);
        while let Some(p) = cur {
            if !seen.contains(&p) {
                seen.push(p.clone());
            }
            cur = p.parent().map(|x| x.to_path_buf());
        }
    }
    for c in &seen {
        if c.join("config").join("game_path.txt").is_file() {
            return c.clone();
        }
    }
    eprintln!("pve-launcher: can't find the repo root (config/game_path.txt) from the exe or cwd");
    std::process::exit(1);
}

impl App {
    fn say(&mut self, text: &str) {
        println!("{}", text);
        let _ = writeln!(self.log, "{} {}", hms(), text);
    }
    fn root(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

fn setting(app: &App, rel: &str) -> String {
    fs::read_to_string(app.root(rel))
        .ok()
        .and_then(|t| t.lines().next().map(|l| l.trim().to_string()))
        .unwrap_or_default()
}

fn read_game(app: &App) -> Option<PathBuf> {
    fs::read_to_string(app.root("config/game_path.txt"))
        .ok()
        .and_then(|t| t.lines().next().map(|l| l.trim().to_string()))
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn is_game(g: &Path) -> bool {
    g.join(EXE_REL).is_file()
}

fn game_running() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else { return false };
    for e in entries.flatten() {
        let cmd = match fs::read(e.path().join("cmdline")) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let low: Vec<u8> = cmd.iter().map(|b| b.to_ascii_lowercase()).collect();
        if String::from_utf8_lossy(&low).contains(GAME_EXE) {
            return true;
        }
    }
    false
}

fn copy2(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = dst.with_extension("tmp");
    fs::copy(src, &tmp)?;
    fs::rename(&tmp, dst)
}

fn copytree(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let ft = e.file_type()?;
        let target = dst.join(e.file_name());
        if ft.is_dir() {
            copytree(&e.path(), &target)?;
        } else if ft.is_file() {
            copy2(&e.path(), &target)?;
        }
    }
    Ok(())
}

fn rmtree(p: &Path) {
    let _ = fs::remove_dir_all(p);
}

/// base + a relative path that may hold ".." segments (the ADDED list uses them).
fn norm(base: &Path, rel: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in base.components() {
        out.push(comp.as_os_str());
    }
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out
}

// ---------------------------------------------------------------- UE4SS.dll PE patch (#161 / UE4SS #345)

fn pe_import_name_offsets(data: &[u8]) -> Result<Vec<(Vec<u8>, usize)>, String> {
    if data.len() < 0x40 {
        return Err("too small".into());
    }
    let pe = u32::from_le_bytes(data[0x3c..0x40].try_into().unwrap()) as usize;
    if pe + 4 > data.len() || &data[pe..pe + 4] != b"PE\0\0" {
        return Err("not a PE file".into());
    }
    let nsec = u16::from_le_bytes(data[pe + 6..pe + 8].try_into().unwrap()) as usize;
    let opt_size = u16::from_le_bytes(data[pe + 20..pe + 22].try_into().unwrap()) as usize;
    let opt = pe + 24;
    if opt + 2 > data.len() || u16::from_le_bytes(data[opt..opt + 2].try_into().unwrap()) != 0x20B {
        return Err("not PE32+".into());
    }
    let imp_rva =
        u32::from_le_bytes(data[opt + 112 + 8..opt + 112 + 12].try_into().unwrap()) as usize;
    let mut secs: Vec<(usize, usize, i64)> = Vec::new();
    for i in 0..nsec {
        let s = opt + opt_size + i * 40;
        if s + 24 > data.len() {
            break;
        }
        let vsize = u32::from_le_bytes(data[s + 8..s + 12].try_into().unwrap()) as usize;
        let va = u32::from_le_bytes(data[s + 12..s + 16].try_into().unwrap()) as usize;
        let raw_size = u32::from_le_bytes(data[s + 16..s + 20].try_into().unwrap()) as usize;
        let raw = u32::from_le_bytes(data[s + 20..s + 24].try_into().unwrap()) as usize;
        // signed: some sections carry a raw offset below their virtual address
        secs.push((va, vsize.max(raw_size), raw as i64 - va as i64));
    }
    let off = |rva: usize| -> Result<usize, String> {
        for (va, span, delta) in &secs {
            if rva >= *va && rva < *va + *span {
                let o = *delta + rva as i64;
                if o < 0 {
                    return Err(format!("RVA {:#x} maps before file start", rva));
                }
                return Ok(o as usize);
            }
        }
        Err(format!("RVA {:#x} outside the sections", rva))
    };
    let mut found = Vec::new();
    let mut d = off(imp_rva)?;
    loop {
        if d + 20 > data.len() {
            break;
        }
        let ilt = u32::from_le_bytes(data[d..d + 4].try_into().unwrap());
        let name_rva = u32::from_le_bytes(data[d + 12..d + 16].try_into().unwrap());
        let iat = u32::from_le_bytes(data[d + 16..d + 20].try_into().unwrap());
        if name_rva == 0 {
            break;
        }
        let n = off(name_rva as usize)?;
        let mut e = n;
        while e < data.len() && data[e] != 0 {
            e += 1;
        }
        if data[n..e].eq_ignore_ascii_case(b"KERNEL32.DLL") {
            let mut t = off(if ilt != 0 { ilt as usize } else { iat as usize })?;
            loop {
                if t + 8 > data.len() {
                    break;
                }
                let entry = u64::from_le_bytes(data[t..t + 8].try_into().unwrap());
                if entry == 0 {
                    break;
                }
                if entry >> 63 == 0 {
                    let s = off((entry & 0x7fff_ffff) as usize)? + 2; // skip the hint
                    let mut e2 = s;
                    while e2 < data.len() && data[e2] != 0 {
                        e2 += 1;
                    }
                    found.push((data[s..e2].to_vec(), s));
                }
                t += 8;
            }
        }
        d += 20;
    }
    Ok(found)
}

fn patch_ue4ss_for_wine(app: &mut App, path: &Path) {
    let res = (|| -> Result<Vec<String>, String> {
        let mut data = fs::read(path).map_err(|e| e.to_string())?;
        let names = pe_import_name_offsets(&data)?;
        let mut done = Vec::new();
        for (old, new) in WINE_IMPORT_SWAPS {
            for (name, s) in &names {
                if name == old && s + old.len() <= data.len() && new.len() <= old.len() {
                    data[*s..*s + new.len()].copy_from_slice(new);
                    for b in &mut data[*s + new.len()..*s + old.len()] {
                        *b = 0;
                    }
                    done.push(String::from_utf8_lossy(old).to_string());
                    break;
                }
            }
        }
        if !done.is_empty() {
            fs::write(path, &data).map_err(|e| e.to_string())?;
        }
        Ok(done)
    })();
    match res {
        Ok(done) => app.say(&format!(
            "  UE4SS.dll for Wine: {} (#161)",
            if done.is_empty() { "nothing to change".to_string() } else { done.join(", ") }
        )),
        Err(e) => app.say(&format!("  couldn't patch UE4SS.dll for Wine: {}", e)),
    }
}

// ---------------------------------------------------------------- the folder switch

fn bin_of(game: &Path) -> PathBuf {
    game.join("RaidGame").join("Binaries").join("Win64")
}

fn ini_of(game: &Path) -> PathBuf {
    game.join("RaidGame").join("Binaries").join("pgos_res").join("pgos_config.ini")
}

fn intro_of(game: &Path) -> PathBuf {
    game.join("RaidGame").join("Content").join("Movies").join("LoadingScreen.mp4")
}

/// Put one original back, unless it is already there.
fn put_back(original: &Path, to: &Path) -> Result<(), String> {
    if same_bytes(original, to) {
        return Ok(());
    }
    copy2(original, to).map_err(|e| format!("couldn't put back {}: {e}", to.display()))
}

/// config/linux_prefix.txt if set, otherwise the launcher's own prefix.
fn chosen_prefix(app: &App) -> PathBuf {
    let want = setting(app, "config/linux_prefix.txt");
    if want.is_empty() { app.root("prefix") } else { shelved(&want) }
}

fn shelved(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
}

fn steam_roots() -> Vec<PathBuf> {
    let home = env::var("HOME").unwrap_or_default();
    [".local/share/Steam", ".steam/steam", ".steam/root",
     ".var/app/com.valvesoftware.Steam/.local/share/Steam"]
        .iter()
        .map(|r| PathBuf::from(&home).join(r))
        .collect()
}

fn proton_dirs(app: &mut App) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        if !root.is_dir() {
            continue;
        }
        libs.push(root.clone());
        if let Ok(vdf) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
            libs.extend(library_folders(&vdf));
        }
    }
    for lib in libs {
        for base in ["steamapps/common", "compatibilitytools.d"] {
            let base = lib.join(base);
            let Ok(names) = fs::read_dir(&base) else { continue };
            let mut names: Vec<PathBuf> = names.flatten().map(|e| e.path()).collect();
            names.sort();
            for d in names {
                if !d.join("proton").is_file() {
                    continue;
                }
                let real = fs::canonicalize(&d).unwrap_or_else(|_| d.clone());
                if seen.contains(&real) {
                    continue;
                }
                seen.push(real);
                found.push(d);
            }
        }
    }
    found.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
    let _ = app;
    found
}

fn chosen_proton(app: &mut App) -> Option<PathBuf> {
    let want = setting(app, "config/linux_proton.txt");
    let dirs = proton_dirs(app);
    if !want.is_empty() {
        let w = shelved(&want);
        for d in &dirs {
            if fs::canonicalize(d).ok().as_ref() == fs::canonicalize(&w).ok().as_ref() {
                return Some(d.clone());
            }
        }
        if w.join("proton").is_file() {
            return Some(w);
        }
    }
    dirs.first().cloned()
}

fn on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

fn umu_run() -> Option<PathBuf> {
    if let Ok(path) = env::var("PATH") {
        for dir in path.split(':') {
            let cand = PathBuf::from(dir).join("umu-run");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let faugus = shelved("~/.local/share/faugus-launcher/umu-run");
    faugus.is_file().then_some(faugus)
}

/// The emulator's identity file, with this install's own Steam ID.
fn account_ini(app: &mut App) -> Option<String> {
    match player_id(&app.root) {
        Ok(id) => Some(format!("[user::general]\naccount_name=MaraudersPvE\naccount_steamid={id}\n")),
        Err(e) => {
            app.say(&format!("  GBE: can't read or save config/player_id.txt: {e}"));
            None
        }
    }
}

// GBE DLL source: the extracted release build wins. Our cross-built baseline
// (docs/INGAME-OVERLAY-PLAN.md) failed with "[S_API FAIL] ... create pipe failed" on
// every boot from 2026-12-24 18:53 on, while the extracted release is the DLL the first
// live boot (ca622990) passed with in this very prefix. Our build stays the fallback
// until it is proven against the real steam_api handshake.
fn gbe_dll_src(app: &App) -> PathBuf {
    let extracted = app.root(
        "third-party/gbe_fork/extracted/release/steamclient_experimental/steamclient64.dll",
    );
    if extracted.is_file() {
        extracted
    } else {
        app.root("third-party/gbe_fork_src/build/win/gmake/release/steamclient_experimental/steamclient64.dll")
    }
}

fn gbe_reg_point(app: &mut App, prefix: &Path) {
    let dst = prefix.join("pfx").join("drive_c").join("steamemu");
    let _ = fs::create_dir_all(&dst);
    let src = gbe_dll_src(app);
    if !src.is_file() {
        return;
    }
    if let Err(e) = copy2(&src, &dst.join("steamclient64.dll")) {
        app.say(&format!("  GBE: can't copy the emu's steamclient into the prefix: {}", e));
        return;
    }
    // The real steam_api64.dll's pipe step does LoadLibrary("steamclient.dll") after the
    // in-process steamclient64 connects; the only steamclient.dll on this PC is 32-bit, so the
    // 64-bit game gets NULL and aborts with "[S_API FAIL] ... create pipe failed" (wine trace,
    // 2026-12-24). Stage the same 64-bit emu build under that name and point the registry's
    // SteamClientDll at it — the shim resolves both names through the ActiveProcess reg values.
    let _ = copy2(&src, &dst.join("steamclient.dll"));
    // The emu resolves steam_settings from its OWN dll folder (C:\steamemu), not the game exe
    // folder: settings_parser's ini path is get_game_settings_path() = the library dir, and only
    // steam_appid.txt has an exe-dir fallback. gbe_reg_restore rmtree's this whole dir, so write
    // the door files on every boot. No overlay ini on purpose (see gbe_steam).
    let ss = dst.join("steam_settings");
    let _ = fs::create_dir_all(&ss);
    let _ = fs::write(ss.join("steam_appid.txt"), format!("{}\n", STEAM_APPID));
    if let Some(ini) = account_ini(app) {
        let _ = fs::write(ss.join("configs.user.ini"), ini);
    }
    let reg = prefix.join("pfx").join("user.reg");
    let Ok(text) = fs::read_to_string(&reg) else {
        app.say("  GBE: can't read the prefix's user.reg; Steam client values left alone");
        return;
    };
    let (out, previous) = point_steam_client(&text);
    // an existing backup holds the true originals: never write ours over them
    let backup = app.root("backup/gbe_steamclient_reg.txt");
    if !backup.exists() {
        let line = |v: Option<String>| v.map(|l| l + "\n").unwrap_or_default();
        let saved = fs::write(app.root("backup/gbe_steamclient32_reg.txt"), line(previous.dll32))
            .and_then(|_| fs::write(&backup, line(previous.dll64)));
        let saved = saved.and_then(|_| {
            fs::write(app.root("backup/gbe_prefix.txt"), format!("{}\n", prefix.display()))
        });
        if let Err(e) = saved {
            app.say(&format!("  GBE: can't back up the prefix's Steam values ({e}); left alone"));
            return;
        }
    }
    match fs::write(&reg, out) {
        Ok(()) => app.say("  GBE: prefix Steam client values -> the emulator in C:\\steamemu (originals in backup/)"),
        Err(e) => app.say(&format!("  GBE: can't write the prefix's user.reg: {e}")),
    }
}

fn gbe_reg_restore(app: &mut App, prefix: &Path) -> Result<(), String> {
    let backup = app.root("backup/gbe_steamclient_reg.txt");
    let backup32 = app.root("backup/gbe_steamclient32_reg.txt");
    let record = app.root("backup/gbe_prefix.txt");
    // the prefix the values were taken from, which need not be the one chosen now
    let recorded = setting(app, "backup/gbe_prefix.txt");
    let prefix = if recorded.is_empty() { prefix.to_path_buf() } else { PathBuf::from(recorded) };
    let reg = prefix.join("pfx").join("user.reg");
    if backup.is_file() && reg.is_file() {
        // an empty file means the value was not there
        let line = |p: &Path| {
            fs::read_to_string(p).ok().and_then(|t| t.lines().next().map(str::to_string))
        };
        let previous = Previous { dll64: line(&backup), dll32: line(&backup32) };
        fs::read_to_string(&reg)
            .and_then(|text| fs::write(&reg, restore_steam_client(&text, &previous)))
            .map_err(|e| format!("couldn't put back {}: {e}", reg.display()))?;
        for used in [&backup, &backup32, &record] {
            let _ = fs::remove_file(used);
        }
    }
    rmtree(&prefix.join("pfx").join("drive_c").join("steamemu"));
    Ok(())
}

fn gbe_steam(app: &mut App, game: &Path, prefix: Option<PathBuf>) {
    let bin = bin_of(game);
    let backup = app.root("backup");
    let _ = fs::create_dir_all(&backup);
    let client = bin.join("steamclient64.dll");
    let sc_backup = backup.join("steamclient64.dll.original");
    if client.is_file() && !sc_backup.exists() {
        let _ = copy2(&client, &sc_backup);
    }
    let src = gbe_dll_src(app);
    if src.is_file() {
        app.say(&format!("  GBE: emulator DLL source: {}", src.display()));
        let _ = copy2(&src, &client);
    }
    let ss = bin.join("steam_settings");
    let _ = fs::create_dir_all(&ss);
    let _ = fs::write(ss.join("steam_appid.txt"), format!("{}\n", STEAM_APPID));
    if let Some(ini) = account_ini(app) {
        let _ = fs::write(ss.join("configs.user.ini"), ini);
    }
    // No configs.overlay.ini on purpose: the emu's experimental overlay never presents in this
    // environment (verified 2026-12-24 with ydotool physical-key test), and
    // enable_experimental_overlay=1 is a prime suspect for the "[S_API FAIL] ... create pipe
    // failed" boot blocker. The carrier for our in-game panel is native/pveoverlay (UE4SS tab).
    if let Some(prefix) = prefix {
        // gbe_reg_restore (the exit settle) rmtree's C:\steamemu, and gbe_reg_point only
        // writes registry lines — without this the NEXT boot's registry would point at a
        // folder that does not exist (the 20:21 boot only worked because a stale
        // C:\steamemu survived). Stage the emu under both names here so the proven 03:12
        // config is self-contained on every boot.
        let emu_dir = prefix.join("pfx").join("drive_c").join("steamemu");
        let _ = fs::create_dir_all(&emu_dir);
        let emu = gbe_dll_src(app);
        if emu.is_file() {
            let _ = copy2(&emu, &emu_dir.join("steamclient64.dll"));
            let _ = copy2(&emu, &emu_dir.join("steamclient.dll"));
        }
        gbe_reg_point(app, &prefix);
    }
    app.say("  GBE: steamclient64.dll swapped for the emulator's (steam_api64.dll untouched); steam_settings identity written beside it (real steamclient in backup/)");
}

/// Where the game's social requests go (written into its pgos_config.ini).
fn pgos_endpoint(app: &App) -> (String, u16) {
    let mut host = "127.0.0.1".to_string();
    // signed-in play needs the stand-in; 7351 is the server's own dashboard
    let mut port = if account::server_url(&app.root).is_some() { 7352 } else { 7351u16 };
    if let Ok(t) = fs::read_to_string(app.root("bridge/backend.txt")) {
        let t = t.trim().to_string();
        if let Some(i) = t.rfind(':') {
            let (h, _) = t.split_at(i);
            if !h.is_empty() {
                host = h.to_string();
            }
        } else if !t.is_empty() && t.contains('.') {
            host = t;
        }
    }
    if let Ok(t) = fs::read_to_string(app.root("bridge/pgos_port.txt")) {
        let t = t.trim().to_string();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(p) = t.parse::<u16>() {
                port = p;
            }
        }
    }
    (host, port)
}

/// With a server set, start the stand-in beside the launcher so the game is answered as your account. Without
/// one, or when something already holds the port, nothing is started.
fn start_pgos_standin(app: &mut App) -> Option<Child> {
    let server = account::server_url(&app.root)?;
    let (host, port) = pgos_endpoint(app);
    if host != "127.0.0.1" {
        return None;
    }
    let (signed, why) = account::refresh(&app.root);
    match &signed {
        Some(s) if s.must_change => app.say("account: your password was reset. Run: pve-launcher account password"),
        Some(s) => app.say(&format!("account: signed in as {} (player {})", s.username, s.number)),
        None => app.say("account: not signed in. Run: pve-launcher account signin"),
    }
    if let Some(why) = why {
        app.say(&format!("account: {why}"));
    }
    if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        app.say(&format!("account: something already listens on port {port}; close it, or the game may not see your account"));
        return None;
    }
    let exe = env::current_exe().ok()?.with_file_name(if cfg!(windows) { "pgos-standin.exe" } else { "pgos-standin" });
    let _ = fs::create_dir_all(app.root("capture"));
    let started = Command::new(&exe)
        .current_dir(&app.root)
        .args(["--port", &port.to_string(), "--log", "capture/pgos-wire.log"])
        .args(["--server", &server, "--token-file", account::TOKEN_FILE])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match started {
        Ok(child) => Some(child),
        Err(e) => {
            app.say(&format!("account: can't start {}: {e}", exe.display()));
            None
        }
    }
}

/// One line from the terminal; a password is not echoed (stty, where there is one).
fn ask(prompt: &str, secret: bool) -> String {
    print!("{prompt}: ");
    let _ = io::stdout().flush();
    let quiet = secret && Command::new("stty").arg("-echo").stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    if quiet {
        let _ = Command::new("stty").arg("echo").stderr(Stdio::null()).status();
        println!();
    }
    line.trim_end_matches(['\r', '\n']).to_string()
}

/// pve-launcher account signup|signin|password|signout|status [--server URL] [--player N]  (N: the second copy)
fn account_command(app: &mut App, what: &str, server: Option<String>, player: u64) -> i32 {
    let project = app.root.clone();
    let result = (|| -> Result<String, String> {
        if let Some(url) = server {
            account::set_server_url(&project, &url)?;
        }
        if what != "status" && what != "signout" && account::server_url(&project).is_none() {
            account::set_server_url(&project, &ask("Server address", false))?;
        }
        let root = account::player_root(&project, player)?;
        match what {
            "signup" | "signin" => {
                let name = ask("Name", false);
                let password = ask("Password", true);
                let signed = if what == "signup" {
                    if ask("Password again", true) != password {
                        return Err("The two passwords differ.".into());
                    }
                    account::sign_up(&root, &name, &password)?
                } else {
                    account::sign_in(&root, &name, &password)?
                };
                let note = if signed.must_change { " Your password was reset: run `account password` now." } else { "" };
                Ok(format!("Signed in as {} (player {}).{note}", signed.username, signed.number))
            }
            "password" => {
                let old = ask("Current password", true);
                let new = ask("New password", true);
                if ask("New password again", true) != new {
                    return Err("The two passwords differ.".into());
                }
                account::change_password(&root, &old, &new).map(|_| "Password changed.".into())
            }
            "signout" => {
                account::sign_out(&root);
                Ok("Signed out.".into())
            }
            "status" => Ok(match account::refresh(&root) {
                (Some(s), why) => format!("Signed in as {} (player {}). {}", s.username, s.number, why.unwrap_or_default()),
                (None, why) => format!("Not signed in. {}", why.unwrap_or_default()),
            }),
            _ => Err("use: account signup, signin, password, signout or status".into()),
        }
    })();
    match result {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            println!("{e}");
            1
        }
    }
}

fn folder_offline(app: &mut App, game: &Path) {
    let bin = bin_of(game);
    let ue4ss = app.root("tools/ue4ss");
    let _ = copy2(&ue4ss.join("dwmapi.dll"), &bin.join("dwmapi.dll"));
    if copy2(&ue4ss.join("UE4SS.dll"), &bin.join("UE4SS.dll")).is_ok() {
        patch_ue4ss_for_wine(app, &bin.join("UE4SS.dll"));
    }
    let _ = copy2(&app.root("config/UE4SS-settings.ini"), &bin.join("UE4SS-settings.ini"));
    let mods = bin.join("Mods");
    rmtree(&mods);
    if let Err(e) = copytree(&ue4ss.join("Mods"), &mods) {
        app.say(&format!("can't copy UE4SS's Mods: {}", e));
    }
    if let Ok(names) = fs::read_dir(app.root("mods")) {
        let mut names: Vec<PathBuf> = names.flatten().map(|e| e.path()).collect();
        names.sort();
        for dir in names {
            if dir.is_dir() {
                let _ = copytree(&dir, &mods.join(dir.file_name().unwrap()));
            }
        }
    }
    let _ = copy2(&app.root("config/mods.txt"), &mods.join("mods.txt"));
    // The mods find the project's files (saves, art, native/*.dll) through require("pveproject").
    let root_wine = format!("{}/", wine_path(&app.root("")));
    for m in ["PvEDirector", "PvEBridge"] {
        let scripts = mods.join(m).join("Scripts");
        if scripts.is_dir() {
            let _ = fs::write(scripts.join("pveproject.lua"), format!("return \"{}\"\n", root_wine));
        }
    }
    if let Some(problem) = pve_launcher::pvemod::finish_pve_mod(&mods, &root_wine) {
        app.say(&problem);
    }
    // Intro swap.
    let skip = setting(app, "config/skip_intro.txt");
    let mut ours_intro = app.root("assets/intro/LoadingScreen.mp4");
    if skip.eq_ignore_ascii_case("on") {
        let alt = app.root("assets/loading/skip_intro.mp4");
        if alt.is_file() {
            ours_intro = alt;
        }
    }
    if ours_intro.is_file() && intro_of(game).is_file() {
        let _ = copy2(&ours_intro, &intro_of(game));
    }
    let female = app.root("assets/female/pak/RaidGame/Content");
    if female.is_dir() {
        let _ = copytree(&female, &game.join("RaidGame").join("Content"));
    }
    // PGOS -> the local backend on a port that REFUSES the websocket upgrade (pvemode's comment:
    // 7350 answers the ws handshake with 101 and the client stalls; a refusing port gives the
    // definitive failure the enter-menu step ran on).
    let (host, port) = pgos_endpoint(app);
    let ini_original =
        copy_source(game).map(|s| ini_of(&s)).unwrap_or_else(|| app.root("backup/pgos_config.ini.original"));
    if let Ok(text) = fs::read_to_string(ini_original) {
        let mut out: Vec<String> = Vec::new();
        for line in text.lines() {
            let key = line.split('=').next().unwrap_or("").trim().to_string();
            match key.as_str() {
                "socket_base_url" => out.push(format!("socket_base_url = ws://{}:{}", host, port)),
                "http_base_url" => out.push(format!("http_base_url = http://{}:{}", host, port)),
                "log_level" => out.push("log_level = 3".to_string()),
                "log_to_console_enable" => out.push("log_to_console_enable = 1".to_string()),
                "title_id" => out.push("title_id = 5cxdjr".to_string()),
                _ => out.push(line.to_string()),
            }
        }
        let _ = fs::write(ini_of(game), out.join("\r\n") + "\r\n");
    }
    let _ = fs::write(app.root("backup/offline_applied"), format!("{}\n", game.display()));
    let prefix = Some(chosen_prefix(app));
    // Undo the 2026-12-24 20:05 proxy/system32 staging: with those, the real api's pipe
    // step resolved "steamclient.dll" to the WRONG client handle (the emu preloaded under
    // that name) and failed "create pipe"; the 03:12 GBE config (ca622990: real api +
    // registry -> C:\steamemu emu + emu steamclient64 in Binaries, NO proxy, NO system32
    // copy) passed to the lobby at 60-80 fps. Default lane = restore the real steam_api64
    // copies, drop the system32 emu, restore the stock registry, then re-stage the proven
    // 03:12 GBE config. PVE_STEAM_PROXY=1 re-arms the parked forwarder; PVE_STEAM_EMU_OFF=1
    // leaves the emu staged off.
    if let Some(p) = &prefix {
        let cur = p
            .join("pfx")
            .join("drive_c")
            .join("windows")
            .join("system32")
            .join("steamclient.dll");
        if cur.is_file() && same_bytes(&cur, &gbe_dll_src(app)) {
            let _ = fs::remove_file(&cur);
            app.say("  steam lane: removed the emu from system32\\steamclient.dll");
        }
        if app.root("backup/gbe_steamclient_reg.txt").is_file() {
            match gbe_reg_restore(app, p) {
                Ok(()) => app.say("  steam lane: registry back to stock before re-staging"),
                Err(e) => app.say(&format!("  steam lane: {e}")),
            }
        }
    }
    {
        // The 20:21 boot proved a backup-file-dependent restore is not enough: the
        // Steamv147 copy (the one the exe actually loads) was still the 20:05 proxy
        // while the other two copies had been restored, because the backup it would
        // have restored from was already consumed by an earlier run. Now: resolve the
        // real dll from a known source (repo backup first, then the first copy that is
        // neither the proxy nor the shim), fix every mismatching copy, then read back
        // and assert every copy matches the source — a leftover can never boot again.
        let mut copies = steam_api_copies(game);
        for rel in [
            "RaidGame/Binaries/Win64/steam_api64.dll",
            "Engine/Binaries/ThirdParty/Steamworks/Win64/steam_api64.dll",
            "Engine/Binaries/ThirdParty/Steamworks/Steamv147/Win64/steam_api64.dll",
        ] {
            let p = game.join(rel);
            if !copies.contains(&p) {
                copies.push(p);
            }
        }
        let proxy = app.root("native/steamproxy.dll");
        let shim = app.root("native/steamshim.dll");
        let known_bad = |p: &Path| {
            (proxy.is_file() && same_bytes(p, &proxy)) || (shim.is_file() && same_bytes(p, &shim))
        };
        let mut src: Option<PathBuf> = None;
        for bak in [
            app.root("backup/steam_api64_bin.dll.original"),
            app.root("backup/steam_api64.dll.original"),
        ] {
            if bak.is_file() {
                src = Some(bak);
                break;
            }
        }
        if src.is_none() {
            src = copies.iter().find(|p| p.is_file() && !known_bad(p)).cloned();
        }
        let mut fixed = 0;
        let mut verified = 0;
        if let Some(src) = src {
            for dst in &copies {
                if !dst.is_file() {
                    continue;
                }
                if same_bytes(dst, &src) {
                    verified += 1;
                    continue;
                }
                if copy2(&src, dst).is_ok() && same_bytes(dst, &src) {
                    fixed += 1;
                    verified += 1;
                }
            }
            for bak in [
                app.root("backup/steam_api64_bin.dll.original"),
                app.root("backup/steam_api64.dll.original"),
            ] {
                let _ = fs::remove_file(&bak);
            }
        }
        app.say(&format!(
            "  steam lane: steam_api64.dll {verified} copy/copies verified real (leftovers fixed: {fixed})"
        ));
    }
    if std::env::var("PVE_STEAM_PROXY").is_ok() {
        proxy_lane(app, game, &prefix);
    }
    if std::env::var("PVE_STEAM_EMU_OFF").is_ok() {
        app.say("  steam lane: PVE_STEAM_EMU_OFF set; emu left staged off");
    } else if app.root("bridge/gbe_steam.txt").is_file() {
        gbe_steam(app, game, prefix.clone());
    }
    // steam_api64.dll -> our own offline replacement (user decision 2026-12-22, option 1):
    // the real shim's pipe step fails offline ("[S_API FAIL] ... create pipe failed" + the
    // game's error dialog); steamshim's non-zero SteamInternal_ContextInit makes the exe
    // skip SteamAPI_Init entirely and hands it a complete offline Steam story
    // (native/steamshim.c, run15-25 playtest history). Swap every copy that exists.
    let shim = app.root("native/steamshim.dll");
    if std::env::var("PVE_STEAM_SHIM").is_ok() && shim.is_file() {
        let copies = steam_api_copies(game);
        let mut swapped = 0;
        for real in copies.clone() {
            if !real.is_file() {
                continue;
            }
            // already in place (a previous offline run left it): never back up the shim
            // as the "original", just count it.
            if same_bytes(&real, &shim) {
                swapped += 1;
                continue;
            }
            let backup = if real == bin.join("steam_api64.dll") {
                app.root("backup/steam_api64_bin.dll.original")
            } else {
                app.root("backup/steam_api64.dll.original")
            };
            if !backup.exists() {
                let _ = copy2(&real, &backup);
            }
            if copy2(&shim, &real).is_ok() {
                swapped += 1;
            }
        }
        if swapped > 0 {
            app.say(&format!(
                "  steamshim: {} steam_api64.dll swapped for the offline shim (real ones in backup/)",
                swapped
            ));
        } else {
            app.say("steamshim: no steam_api64.dll found under the game; left alone");
        }
        // self-proof for the boot: every copy that exists must now be the shim
        // byte-for-byte, or the exe loads the real DLL and the error box returns.
        let mut verified = 0;
        for real in &copies {
            if !real.is_file() {
                continue;
            }
            if same_bytes(real, &shim) {
                verified += 1;
            } else {
                app.say(&format!(
                    "  steamshim: WARNING {} is still not the shim after swap!",
                    real.display()
                ));
            }
        }
        app.say(&format!(
            "  steamshim: verified {verified}/{} copies in place",
            copies.len()
        ));
    }
}

fn steamworks_dir(game: &Path) -> Option<PathBuf> {
    for anc in bin_of(game).ancestors() {
        let p = anc.join("Engine").join("Binaries").join("ThirdParty").join("Steamworks");
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    match (fs::read(a), fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn walk_for(dir: &Path, name: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk_for(&p, name, out);
        } else if p.file_name().map(|f| f == name).unwrap_or(false) {
            out.push(p);
        }
    }
}

// Every steam_api64.dll the game ships: the whole Steamworks tree (the exe loads
// the Steamv147 subdir copy, NOT the plain Win64 one — wine trace + the exe's own
// relative-path string) plus the Binaries decoy. Swapping only one of these is
// how the 20:00 proxy boot missed the loaded copy.
fn steam_api_copies(game: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(w) = steamworks_dir(game) {
        walk_for(&w, "steam_api64.dll", &mut out);
    }
    out.push(bin_of(game).join("steam_api64.dll"));
    out
}

// Proxy lane (2026-12-24): put native/steamproxy.dll where the exe imports
// steam_api64.dll; the real dll (first non-proxy copy found) is staged into the
// prefix as C:\steamemu\steamreal.dll for the proxy to forward to. The proxy's
// DllMain preloads the emu under the pipe step's search-skipped name before the
// exe's SteamAPI_Init runs, so the real dll's LoadLibrary("steamclient.dll")
// finds a loaded module and the pipe connects to the emulator.
fn proxy_lane(app: &mut App, game: &Path, prefix: &Option<PathBuf>) {
    let Some(prefix) = prefix else {
        app.say("  proxy lane: no prefix found; skipped");
        return;
    };
    let proxy = app.root("native/steamproxy.dll");
    if !proxy.is_file() {
        app.say("  proxy lane: native/steamproxy.dll missing; skipped");
        return;
    }
    let dst = prefix.join("pfx").join("drive_c").join("steamemu");
    let _ = fs::create_dir_all(&dst);
    let copies = steam_api_copies(game);
    if let Some(src) = copies.iter().find(|p| p.is_file() && !same_bytes(p, &proxy)) {
        let _ = copy2(src, &dst.join("steamreal.dll"));
    }
    let mut placed = 0;
    for real in copies {
        if !real.is_file() {
            continue;
        }
        if same_bytes(&real, &proxy) {
            placed += 1;
            continue;
        }
        let backup = if real == bin_of(game).join("steam_api64.dll") {
            app.root("backup/steam_api64_bin.dll.original")
        } else {
            app.root("backup/steam_api64.dll.original")
        };
        if !backup.exists() {
            let _ = copy2(&real, &backup);
        }
        if copy2(&proxy, &real).is_ok() {
            placed += 1;
        }
    }
    // Second door for the pipe step (the optiscaler/umu-style prefix injection the
    // user named 2026-12-24): a bare-name LoadLibrary("steamclient.dll") also
    // searches the prefix's system32, so stage the 64-bit emu there under that
    // name too — whichever LoadLibrary semantics the real dll uses, the emu is
    // either already in the process (proxy) or findable by name (system32).
    let s32 = prefix.join("pfx").join("drive_c").join("windows").join("system32");
    let mut s32_staged = false;
    if s32.is_dir() {
        let emu = gbe_dll_src(app);
        let cur = s32.join("steamclient.dll");
        if emu.is_file() && !same_bytes(&cur, &emu) {
            let bak = app.root("backup/steamclient_sys32.dll.original");
            if cur.is_file() && !bak.exists() {
                let _ = copy2(&cur, &bak);
            }
            if copy2(&emu, &cur).is_ok() {
                s32_staged = true;
            }
        }
    }
    app.say(&format!(
        "  proxy lane: {placed} steam_api64.dll copy/copies behind the forwarder; real dll staged as steamreal.dll{}",
        if s32_staged { "; emu also in system32 as steamclient.dll" } else { "" }
    ));
}

/// Undo an offline run. Our copy takes its originals from the Steam game. A Steam folder used by an
/// earlier version gets the old backups, and only over what we can see we changed there.
fn folder_online(app: &mut App, game: &Path) -> Result<(), String> {
    // UE4SS.log goes first: it's the only record of why a modded start failed (#161).
    let log = bin_of(game).join("UE4SS.log");
    if log.is_file() {
        let _ = copy2(&log, &app.root("backend/last_game.log"));
    }
    let source = copy_source(game);
    let bin = bin_of(game);
    let mut failed: Vec<String> = Vec::new();
    for rel in ADDED {
        let p = norm(&bin, rel);
        if p.is_dir() {
            rmtree(&p);
        } else {
            let _ = fs::remove_file(&p);
        }
        if p.exists() {
            failed.push(format!("couldn't remove {}", p.display()));
        }
    }
    // a swapped library: from the Steam game if we have it there, else from the backup
    let mut swapped = vec![
        ("backup/steamclient64.dll.original", bin.join("steamclient64.dll")),
        ("backup/steam_api64_bin.dll.original", bin.join("steam_api64.dll")),
    ];
    if let Some(w) = steamworks_dir(game) {
        swapped.push(("backup/steam_api64.dll.original", w.join("Win64").join("steam_api64.dll")));
    }
    for (backup, to) in swapped {
        let backup = app.root(backup);
        let stock = source
            .as_ref()
            .and_then(|s| to.strip_prefix(game).ok().map(|rel| s.join(rel)))
            .filter(|p| p.is_file());
        let Some(original) = stock.or_else(|| Some(backup.clone()).filter(|b| b.is_file())) else {
            continue;
        };
        match put_back(&original, &to) {
            Ok(()) => {
                let _ = fs::remove_file(&backup);
            }
            Err(e) => failed.push(e),
        }
    }
    rmtree(&bin.join("steam_settings"));
    let prefix = chosen_prefix(app);
    if let Err(e) = gbe_reg_restore(app, &prefix) {
        failed.push(e);
    }
    let ini = ini_of(game);
    let intro = intro_of(game);
    let originals = match &source {
        Some(s) => vec![(ini_of(s), ini), (intro_of(s), intro)],
        None => {
            let mut ours = Vec::new();
            // the game's own settings are https; only our offline settings are plain http
            if fs::read_to_string(&ini).is_ok_and(|t| t.contains("http_base_url = http://")) {
                ours.push((app.root("backup/pgos_config.ini.original"), ini));
            }
            if ["assets/intro/LoadingScreen.mp4", "assets/loading/skip_intro.mp4"]
                .iter()
                .any(|a| same_bytes(&app.root(a), &intro))
            {
                ours.push((app.root("backup/LoadingScreen.mp4.original"), intro));
            }
            ours
        }
    };
    for (original, to) in originals {
        if original.is_file() {
            if let Err(e) = put_back(&original, &to) {
                failed.push(e);
            }
        }
    }
    if !failed.is_empty() {
        return Err(failed.join("; "));
    }
    // this folder is stock again: nothing left to recover
    if Path::new(&setting(app, "backup/offline_applied")) == game {
        let _ = fs::remove_file(app.root("backup/offline_applied"));
    }
    Ok(())
}

fn use_proton_steamclient(app: &mut App, game: &Path, prefix: &Path) {
    if app.root("bridge/gbe_steam.txt").is_file() {
        app.say("  GBE mode on: the emulator's steamclient64.dll stays in Binaries/Win64 (#161's move-aside stands down)");
        return;
    }
    let mode = {
        let s = setting(app, "config/linux_steamclient.txt");
        if s.is_empty() { "remove".to_string() } else { s }
    };
    if mode == "off" {
        return;
    }
    let dll = prefix.join("pfx").join("drive_c").join("Program Files (x86)").join("Steam").join("steamclient64.dll");
    let mine = bin_of(game).join("steamclient64.dll");
    let sc_backup = app.root("backup/steamclient64.dll.original");
    if mine.is_file() && !sc_backup.exists() {
        let _ = copy2(&mine, &sc_backup);
    }
    if mode == "proton" && dll.is_file() {
        let _ = copy2(&dll, &mine);
        app.say("  Binaries/Win64/steamclient64.dll: Proton's for this start (the game's own goes back when it closes)");
    } else if mine.is_file() {
        let _ = fs::remove_file(&mine);
        app.say("  Binaries/Win64/steamclient64.dll: moved aside for this start (it goes back when the game closes)");
    }
}

// ---------------------------------------------------------------- saves (subset of launcher/saves.py)

fn active_save(app: &App) -> Option<String> {
    fs::read_to_string(app.root("backend/active_save.txt"))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn state_readable(p: &Path) -> bool {
    fs::read_to_string(p)
        .map(|t| t.contains("\"playerstats\"") && t.contains("\"inventory\""))
        .unwrap_or(false)
}

fn meta_played(folder: &Path) -> f64 {
    fs::read_to_string(folder.join("meta.json"))
        .ok()
        .and_then(|t| {
            let i = t.find("\"played\"")?;
            let colon = t[i..].find(':')? + i;
            let start = colon + 1;
            let end = t[start..]
                .find(|c| c == ',' || c == '\n' || c == '\r' || c == '}')
                .map(|k| start + k)
                .unwrap_or(t.len());
            t[start..end].trim().parse::<f64>().ok()
        })
        .unwrap_or_else(|| {
            fs::metadata(folder)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0)
        })
}

fn set_meta_played(app: &App, sid: &str) {
    let path = app.root("backend/saves").join(sid).join("meta.json");
    let Ok(text) = fs::read_to_string(&path) else { return };
    let now = now_secs();
    let mut out = text;
    if let Some(i) = out.find("\"played\"") {
        if let Some(colon) = out[i..].find(':') {
            let start = i + colon + 1;
            let end = out[start..]
                .find(|c| c == ',' || c == '\n' || c == '\r' || c == '}')
                .map(|k| start + k)
                .unwrap_or(out.len());
            out.replace_range(start..end, &format!(" {}", now));
        }
    }
    let _ = fs::write(&path, out);
}

fn save_listing(app: &mut App) -> Vec<(String, f64, bool)> {
    let saves = app.root("backend/saves");
    let mut out: Vec<(String, f64, bool)> = Vec::new();
    let Ok(names) = fs::read_dir(&saves) else { return out };
    let mut names: Vec<PathBuf> = names.flatten().map(|e| e.path()).collect();
    names.sort();
    for folder in names {
        if !folder.is_dir() {
            continue;
        }
        let sid = folder.file_name().unwrap().to_string_lossy().to_string();
        let damaged = !state_readable(&folder.join("state.json"));
        let played = meta_played(&folder);
        out.push((sid, played, damaged));
    }
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn meta_stash_rows(app: &App, sid: &str) -> i64 {
    let Ok(text) = fs::read_to_string(app.root("backend/saves").join(sid).join("meta.json")) else {
        return STASH_H;
    };
    let mut rows = None;
    if let Some(i) = text.find("\"stash_rows\"") {
        if let Some(colon) = text[i..].find(':') {
            let start = i + colon + 1;
            let end = text[start..]
                .find(|c| c == ',' || c == '\n' || c == '\r' || c == '}')
                .map(|k| start + k)
                .unwrap_or(text.len());
            rows = text[start..end].trim().parse::<i64>().ok();
        }
    }
    if rows.is_none() && text.contains("\"double_stash\": true") {
        rows = Some(20);
    }
    rows.unwrap_or(STASH_H).min(25)
}

fn settle(app: &mut App) {
    let Some(sid) = active_save(app) else { return };
    let live = app.root("backend/state.json");
    let folder = app.root("backend/saves").join(&sid);
    if folder.is_dir() && live.is_file() {
        let _ = copy2(&live, &folder.join("state.json"));
        let crew = app.root("backend/crew.lua");
        if crew.is_file() {
            let _ = copy2(&crew, &folder.join("crew.lua"));
        }
        let raid_copy = app.root("backend/state.before-last-raid.json");
        if raid_copy.is_file() {
            let _ = copy2(&raid_copy, &folder.join("before-last-raid.json"));
            let _ = fs::remove_file(&raid_copy);
            let crew_undo_src = app.root("backend/crew.before-last-raid.lua");
            if crew_undo_src.is_file() {
                let _ = copy2(&crew_undo_src, &folder.join("before-last-raid-crew.lua"));
            } else {
                let _ = fs::remove_file(folder.join("before-last-raid-crew.lua"));
            }
        }
        let _ = fs::remove_file(app.root("backend/crew.before-last-raid.lua"));
        set_meta_played(app, &sid);
    }
    let _ = fs::remove_file(app.root("backend/active_save.txt"));
}

fn saves_activate(app: &mut App, sid: &str) {
    settle(app);
    let folder = app.root("backend/saves").join(sid);
    let _ = copy2(&folder.join("state.json"), &app.root("backend/state.json"));
    if folder.join("crew.lua").is_file() {
        let _ = copy2(&folder.join("crew.lua"), &app.root("backend/crew.lua"));
    }
    let _ = fs::remove_file(app.root("backend/crew.before-last-raid.lua"));
    let rows = meta_stash_rows(app, sid);
    if rows != STASH_H {
        let _ = fs::write(app.root("config/stash_rows.txt"), format!("{}\n", rows));
    } else {
        let _ = fs::remove_file(app.root("config/stash_rows.txt"));
    }
    let _ = fs::remove_file(app.root("backend/state.before-last-raid.json"));
    let _ = fs::write(app.root("backend/active_save.txt"), sid);
}

fn pick_save(app: &mut App, want: Option<String>) -> Option<String> {
    let ids: Vec<(String, bool)> = save_listing(app)
        .into_iter()
        .map(|(id, _, damaged)| (id, damaged))
        .collect();
    let ok = |id: &str| ids.iter().any(|(i, d)| i == id && !*d);
    if let Some(w) = want {
        if ok(&w) {
            return Some(w);
        }
    }
    let s = setting(app, "config/linux_save.txt");
    if !s.is_empty() && ok(&s) {
        return Some(s);
    }
    ids.into_iter().find(|(_, d)| !d).map(|(id, _)| id)
}

// ---------------------------------------------------------------- stand-in backend

fn port_open(port: &str) -> bool {
    TcpStream::connect_timeout(
        &("127.0.0.1".parse::<std::net::Ipv4Addr>().unwrap(), port.parse::<u16>().unwrap_or(0))
            .into(),
        Duration::from_millis(300),
    )
    .is_ok()
}

fn start_standin(app: &mut App) -> (Option<Child>, Option<String>) {
    if port_open(STANDIN_PORT) {
        return (None, None);
    }
    use std::os::unix::process::CommandExt as _;
    let script = app.root("backend/nakama_standin.py");
    let child = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .arg("--port")
        .arg(STANDIN_PORT)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (None, Some(format!("the offline backend didn't start: {}", e))),
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        if port_open(STANDIN_PORT) {
            return (Some(child), None);
        }
        if let Ok(None) = child.try_wait() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let why = fs::read_to_string(app.root("backend/standin_err.log"))
        .ok()
        .and_then(|t| t.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_string()));
    let _ = child.kill();
    let problem = match why {
        Some(w) => format!("the offline backend stopped: {} (backend/standin_err.log)", w),
        None => format!(
            "the offline backend didn't answer on port {} within 15 s (backend/server.log)",
            STANDIN_PORT
        ),
    };
    (None, Some(problem))
}

fn stop_standin(child: &mut Option<Child>) {
    if let Some(c) = child {
        let _ = c.kill();
        let _ = c.wait();
    }
}

// ---------------------------------------------------------------- the run

fn recover(app: &mut App) -> Result<(), String> {
    let marked = setting(app, "backup/offline_applied");
    if marked.is_empty() || game_running() {
        return Ok(());
    }
    let game = PathBuf::from(&marked);
    if !is_game(&game) {
        let ours = app.root.join(shelved(&setting(app, "config/game_copy.txt")));
        if !game.exists() && game == ours {
            let _ = fs::remove_file(app.root("backup/offline_applied"));
            return Ok(());
        }
        return Err(format!(
            "an offline run left {marked} modded, and it can't be found. Run Steam's 'Verify \
             integrity of game files', then delete backup/offline_applied"
        ));
    }
    let restored = folder_online(app, &game);
    settle(app);
    restored?;
    app.say("The last offline game didn't close cleanly: the game folder is back to stock and the save is put back.");
    Ok(())
}

// ---------------------------------------------------------------- our own copy of the game

/// The Steam install, from Steam's library files, else from config/game_path.txt.
fn steam_game(app: &App) -> Option<SteamGame> {
    if let Some(found) = find_game(&steam_roots(), STEAM_APPID) {
        return Some(found);
    }
    let dir = read_game(app).filter(|g| is_game(g))?;
    let library = dir.ancestors().nth(3)?.to_path_buf(); // <library>/steamapps/common/<game>
    let build_id = fs::read_to_string(library.join(format!("steamapps/appmanifest_{STEAM_APPID}.acf")))
        .ok()
        .and_then(|t| parse_manifest(&t))
        .map(|(_, build)| build)
        .unwrap_or_default();
    Some(SteamGame { dir, library, build_id })
}

/// The launcher's copy, if one is configured and built. Never any other game folder.
fn built_copy(app: &App) -> Option<PathBuf> {
    let set = setting(app, "config/game_copy.txt");
    (!set.is_empty()).then(|| app.root.join(shelved(&set))).filter(|g| is_game(g) && copy_source(g).is_some())
}

/// Build or refresh our own copy of the game and return it. The Steam folder is only read, after an
/// earlier offline run that used it has been undone.
fn own_game(app: &mut App) -> Result<PathBuf, String> {
    if game_running() {
        return Err("the game is running: close it first".to_string());
    }
    recover(app)?;
    let game = steam_game(app).ok_or(
        "can't find the game: install Marauders in Steam, or set config/game_path.txt",
    )?;
    let set = setting(app, "config/game_copy.txt");
    let dest = if set.is_empty() {
        // on Steam's drive, so the large files can be linked
        game.library.join("marauders-pve/game")
    } else {
        app.root.join(shelved(&set))
    };
    app.say(&format!("  checking the game copy in {} (the first time takes a while)", dest.display()));
    let report = ensure_copy(&game, &dest, &system_link).map_err(|e| e.to_string())?;
    app.say(&format!(
        "  game copy: linked {}, copied {}, unchanged {}, removed {}",
        report.linked, report.copied, report.unchanged, report.removed
    ));
    let _ = fs::create_dir_all(app.root("config"));
    fs::write(app.root("config/game_copy.txt"), format!("{}\n", dest.display()))
        .map_err(|e| format!("can't write config/game_copy.txt: {e}"))?;
    Ok(dest)
}

fn init_prefix(app: &App, umu: &Path, proton: &Path, prefix: &Path) -> Result<(), String> {
    fs::create_dir_all(prefix).map_err(|e| format!("can't make {}: {e}", prefix.display()))?;
    let mut cmd = Command::new(umu);
    cmd.args(["wineboot", "-u"]);
    cmd.env("PROTONPATH", proton);
    cmd.env("WINEPREFIX", prefix);
    cmd.env("GAMEID", format!("umu-{}", STEAM_APPID));
    if let (Ok(out), Ok(err)) = (app.log.try_clone(), app.log.try_clone()) {
        cmd.stdout(Stdio::from(out));
        cmd.stderr(Stdio::from(err));
    }
    let status = cmd.status().map_err(|e| format!("can't run umu-run: {e}"))?;
    if needs_init(prefix) {
        return Err(format!(
            "the Proton prefix was not set up ({status}): see backend/linux_launch.log"
        ));
    }
    Ok(())
}

fn run(app: &mut App, sid_arg: Option<String>, extra: Vec<String>) -> i32 {
    if let Err(e) = recover(app) {
        app.say(&format!("pve-launcher: {e}"));
        return 1;
    }
    let Some(umu) = umu_run() else {
        app.say("pve-launcher: umu-run isn't installed (the Faugus launcher ships one, or install umu-launcher)");
        return 1;
    };
    let Some(proton) = chosen_proton(app) else {
        app.say("pve-launcher: no Proton found or chosen: pick one on the launcher's LINUX page");
        return 1;
    };
    let prefix = chosen_prefix(app);
    let Some(sid) = pick_save(app, sid_arg) else {
        app.say("pve-launcher: no saves yet (create one from the launcher panel first)");
        return 1;
    };
    let _ = fs::write(app.root("config/linux_save.txt"), format!("{}\n", sid));
    app.say(&format!("pve-launcher: playing save '{}' without Steam's command (Proton: {}).", sid, proton.display()));
    let game = match own_game(app) {
        Ok(game) => game,
        Err(e) => {
            app.say(&format!("pve-launcher: {e}"));
            return 1;
        }
    };
    // both of these rewrite the registry, so they come before folder_offline edits it
    let new = needs_init(&prefix);
    if new || needs_update(&prefix, &proton) {
        let what = if new { "setting up a new" } else { "updating the" };
        app.say(&format!("pve-launcher: {what} Proton prefix in {}", prefix.display()));
        if let Err(e) = init_prefix(app, &umu, &proton, &prefix) {
            app.say(&format!("pve-launcher: {e}"));
            return 1;
        }
    }
    saves_activate(app, &sid);
    let mut standin: Option<Child> = None;
    if app.root("bridge/offline_backend").is_file() {
        let (c, problem) = start_standin(app);
        if let Some(p) = problem {
            app.say(&format!("Marauders Offline can't start: {}", p));
            return 1;
        }
        standin = c;
    }
    folder_offline(app, &game);
    let mut account_standin = start_pgos_standin(app);
    app.say("The game copy goes back to stock when the game closes.");
    use_proton_steamclient(app, &game, &prefix);
    app.say(&format!("  {}steamclient64.dll: {}", if bin_of(&game).join("steamclient64.dll").is_file() { "" } else { "" }, "see the swap lines above"));
    app.say(&format!("  working folder: {}", game.display()));
    let args: Vec<String> = setting(app, "config/linux_launch_args.txt")
        .split_whitespace()
        .map(|s| s.to_string())
        .chain(extra)
        .collect();
    let toggles = setting(app, "config/linux_toggles.txt");
    let gamemode = toggled(&toggles, "gamemode").then(|| on_path("gamemoderun")).flatten();
    let mut cmd = match gamemode {
        Some(wrapper) => {
            let mut c = Command::new(wrapper);
            c.arg(&umu);
            c
        }
        None => Command::new(&umu),
    };
    cmd.arg(game.join(EXE_REL)).arg("-nosplash").args(&args);
    cmd.current_dir(&game);
    let extra_env = fs::read_to_string(app.root("config/linux_env.txt"))
        .map(|t| parse_env_lines(&t))
        .unwrap_or_default();
    cmd.env("PROTONPATH", &proton);
    cmd.env("WINEPREFIX", &prefix);
    cmd.env("STEAM_COMPAT_DATA_PATH", &prefix);
    cmd.env("GAMEID", format!("umu-{}", STEAM_APPID));
    cmd.env("SteamAppId", STEAM_APPID);
    cmd.env("SteamGameId", STEAM_APPID);
    // the user's own variables come after these, so theirs win
    for (k, v) in realtime_trust(&app.root).into_iter().chain(toggle_env(&toggles)).chain(game_env(&extra_env, app.root("bridge/gbe_steam.txt").is_file())) {
        cmd.env(k, v);
    }
    let current = env::var("WINEDLLOVERRIDES").unwrap_or_default();
    cmd.env("WINEDLLOVERRIDES", dll_overrides(&current));
    app.say(&format!("running: {}", cmd.get_args().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")));
    let out = app.log.try_clone();
    if let Ok(f) = &out {
        // wine/proton trace floods stderr; pvemode sent the game's own output to
        // backend/linux_launch.log too, so do the same instead of flooding the caller
        cmd.stdout(Stdio::from(f.try_clone().unwrap()));
        cmd.stderr(Stdio::from(f.try_clone().unwrap()));
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            app.say(&format!("pve-launcher: can't start the game: {}", e));
            stop_standin(&mut standin);
            stop_standin(&mut account_standin);
            if let Err(e) = folder_online(app, &game) {
                app.say(&e);
            }
            return 1;
        }
    };
    let code = child.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    app.say(&format!("the game exited with code {}", code));
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while game_running() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
    }
    stop_standin(&mut standin);
    stop_standin(&mut account_standin);
    if !game_running() {
        if let Err(e) = folder_online(app, &game) {
            app.say(&format!("{e}. The next start tries again."));
        }
        settle(app);
    } else {
        app.say("The game is still running: the next start puts the game copy back.");
    }
    code
}

fn lock(root: &Path) -> Result<fs::File, String> {
    let path = root.join("backup/launcher.lock");
    let file = fs::create_dir_all(root.join("backup"))
        .and_then(|()| fs::File::create(&path))
        .map_err(|e| format!("can't write {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => {
            Err("the launcher is already running (the first start copies the game: give it time)".into())
        }
        Err(fs::TryLockError::Error(e)) => Err(format!("can't lock {}: {e}", path.display())),
    }
}

/// pve-launcher second [--player N] [--addr HOST[:PORT]] [--resx W --resy H]. The host holds the launcher's
/// lock, so this takes its own.
fn second_command(app: &mut App, player: u64, addr: Option<String>, size: Option<(u32, u32)>) -> i32 {
    let result = (|| -> Result<i32, String> {
        let game = built_copy(app).ok_or("no game copy yet: start the host first (Play)")?;
        let umu = umu_run().ok_or("umu-run isn't installed")?;
        let proton = chosen_proton(app).ok_or("no Proton found or chosen")?;
        let standin = env::current_exe().map_err(|e| e.to_string())?.with_file_name("pgos-standin");
        let setup = second::Setup {
            root: app.root.clone(),
            game,
            umu,
            proton,
            host_prefix: chosen_prefix(app),
            legacycompat: shelved("~/.local/share/Steam/legacycompat"),
            standin,
            player,
            addr: addr.unwrap_or_else(|| "127.0.0.1".into()),
            size,
            steam: PathBuf::from("steam"),
            steam_dir: shelved("~/.steam"),
            steam_wait: Duration::from_secs(180),
        };
        let lock = fs::create_dir_all(app.root("backup"))
            .and_then(|()| fs::File::create(app.root(&format!("backup/joiner{player}.lock"))))
            .map_err(|e| format!("can't make the lock file: {e}"))?;
        if lock.try_lock().is_err() {
            // a copy of this player is still open: close it and start afresh
            app.say(&format!("closing the copy of player {player} that is still open"));
            second::close_copy(&second::prefix_of(&setup));
            let gone = (0..150).any(|_| {
                std::thread::sleep(Duration::from_millis(200));
                lock.try_lock().is_ok()
            });
            if !gone {
                return Err(format!("player {player}'s copy is still running: close it first"));
            }
        }
        second::run(&setup, &mut app.log)
    })();
    result.unwrap_or_else(|e| {
        app.say(&format!("pve-launcher: {e}"));
        1
    })
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("run");
    let mut sid_arg: Option<String> = None;
    let mut server_arg: Option<String> = None;
    let mut player_arg: u64 = 1;
    let mut addr_arg: Option<String> = None;
    let (mut width, mut height): (Option<u32>, Option<u32>) = (None, None);
    let mut extra: Vec<String> = Vec::new();
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--server" => {
                server_arg = args.get(i + 1).cloned();
                i += 1;
            }
            "--player" => {
                player_arg = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(1);
                i += 1;
            }
            "--addr" => {
                addr_arg = args.get(i + 1).cloned();
                i += 1;
            }
            "--resx" => {
                width = args.get(i + 1).and_then(|n| n.parse().ok());
                i += 1;
            }
            "--resy" => {
                height = args.get(i + 1).and_then(|n| n.parse().ok());
                i += 1;
            }
            "--sid" => {
                sid_arg = args.get(i + 1).cloned();
                i += 1;
            }
            "--" => {
                extra.extend(args[i + 1..].iter().cloned());
                break;
            }
            _ => i += 1,
        }
    }
    let root = find_root();
    // held until the process ends
    let _lock = match cmd {
        "run" | "copy" | "online" => match lock(&root) {
            Ok(file) => Some(file),
            Err(e) => {
                println!("pve-launcher: {e}");
                std::process::exit(1);
            }
        },
        _ => None,
    };
    // the second copy writes its own: the host's log is still in use
    let second = player_arg.max(2);
    let log_path = root.join("backend").join(match cmd {
        "second" => format!("joiner{second}_launch.log"),
        _ => "linux_launch.log".to_string(),
    });
    let _ = fs::create_dir_all(log_path.parent().unwrap());
    // appended to, so the second copy's lines and its game's output do not write over each other
    let log = fs::File::create(&log_path).and_then(|_| fs::OpenOptions::new().append(true).open(&log_path)).unwrap_or_else(|e| {
        eprintln!("pve-launcher: can't write the launch log: {}", e);
        std::process::exit(1);
    });
    let mut app = App { root, log };
    let code = match cmd {
        "account" => account_command(&mut app, args.get(1).map_or("status", |s| s.as_str()), server_arg, player_arg),
        "second" => second_command(&mut app, second, addr_arg, width.zip(height)),
        "run" => run(&mut app, sid_arg, extra),
        "copy" => match own_game(&mut app) {
            Ok(_) => 0,
            Err(e) => {
                app.say(&format!("pve-launcher: {e}"));
                1
            }
        },
        "online" => {
            let done = recover(&mut app).and_then(|()| match built_copy(&app) {
                Some(game) => {
                    let restored = folder_online(&mut app, &game);
                    settle(&mut app);
                    restored.map(|()| app.say("the game copy is back to stock and the save is put back"))
                }
                None => {
                    app.say("pve-launcher: no game copy yet; nothing to put back");
                    Ok(())
                }
            });
            match done {
                Ok(()) => 0,
                Err(e) => {
                    app.say(&format!("pve-launcher: {e}"));
                    1
                }
            }
        }
        "status" => {
            if let Some(game) = built_copy(&app) {
                let mode = if bin_of(&game).join("dwmapi.dll").is_file() { "offline" } else { "online" };
                app.say(&format!("the game copy is {}", mode));
            } else {
                app.say("no game copy yet");
            }
            0
        }
        other => {
            app.say(&format!("pve-launcher: unknown command '{}': use run, second, copy, online, status or account", other));
            1
        }
    };
    std::process::exit(code);
}