// What the screens can ask for. Carried over from the egui window (crates/pve-gui/src/main.rs); it reads and
// writes the same files, so the two windows, the game's mod and pve-launcher cannot disagree.

use std::collections::BTreeMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pve_gui::{saves, update, OptionsPage, GATE_TIMES, RAID_LENGTHS};
use pve_launcher::account;
use pve_launcher::gamecopy::copy_source;
use pve_launcher::launchenv::{parse_env_lines, protected, toggled};
use pve_launcher::steam::{find_game, EXE_REL};
use serde_json::{json, Value};

use crate::{art, proton};

type R = Result<Value, String>;

/// The game's raid maps and the stations the mod has seen on each (mods/PvEDirector/Scripts/mappick.lua).
/// A station's second word is its deck plan in assets/minimap, empty when there is none.
const MAPS: [(&str, &str, &str, &[(&str, &str)]); 6] = [
    ("Space_Solo_01", "Solo 1", "solo map", &[("Spaceport", "Spaceport_01"), ("Fortress", "Fortress_01"), ("Merchant ship", "MerchantShip_01")]),
    ("Space_Solo_02", "Solo 2", "solo map", &[("Penal Colony", "Penal_Colony_01"), ("Rebel Base", "Rebel_Base_01"), ("Mini Mine", "Mini_Mine_01"), ("Asteroid Mine", "Asteriod_Mine_Large_01"), ("Capital Ship", "")]),
    ("Space_Alpha", "Alpha", "crew map", &[("Rebel Base", "Rebel_Base_01"), ("Spaceport", "Spaceport_01"), ("Fortress", "Fortress_01")]),
    ("Space_Beta", "Beta", "crew map", &[("Penal Colony", "Penal_Colony_01"), ("Asteroid Mine", "Asteriod_Mine_Large_01"), ("Capital Ship", "")]),
    ("Space_Charlie", "Charlie", "crew map", &[("Mini Mine", "Mini_Mine_01"), ("Colony Cruiser", "Colony_Cruiser_01"), ("Planet Killer", "Planet_Killer_01")]),
    ("Space_Delta", "Delta", "crew map", &[("Navy Outpost", "Navy_Outpost_01"), ("Moon Base", "MoonBase_01"), ("Merchant ship", "MerchantShip_01")]),
];

const DEV_MODS: [(&str, &str); 5] = [
    ("PveNativeSpike", "Ship-feed observer. Slows raids badly: only on while dumping the ship feed."),
    ("ConsoleEnablerMod", "Lets a key open the UE4SS console window."),
    ("ConsoleCommandsMod", "Extra commands inside that console."),
    ("CheatManagerEnablerMod", "Unlocks the game's cheat manager."),
    ("PveOverlay", "The overlay mod itself (the show/hide panel)."),
];

#[derive(Default)]
struct Play {
    running: bool,
    note: String,
}

/// The Proton download in hand: one at a time.
#[derive(Default)]
struct Job {
    active: bool,
    name: String,
    stage: String,
    done: u64,
    total: u64,
    error: String,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct Launcher {
    pub root: PathBuf,
    play: Arc<Mutex<Play>>,
    job: Arc<Mutex<Job>>,
    /// The release lists last fetched, by source: an install names a tag from these, never an address.
    releases: Arc<Mutex<BTreeMap<String, Vec<proton::Release>>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).map(|t| t.trim().to_string()).unwrap_or_default()
}

fn write(root: &Path, rel: &str, text: &str) -> Result<(), String> {
    let path = root.join(rel);
    let fail = |e: std::io::Error| format!("Couldn't write {}: {e}", path.display());
    std::fs::create_dir_all(path.parent().expect("a file under the root")).map_err(fail)?;
    std::fs::write(&path, text).map_err(fail)
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key].as_str().unwrap_or("").trim()
}

/// The second copy's player number.
fn player(args: &Value) -> u64 {
    args["player"].as_u64().unwrap_or(2).clamp(2, 9)
}

/// A save's folder name: never a path.
fn sid(args: &Value) -> Result<&str, String> {
    let id = text(args, "id");
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\']) {
        return Err("No such save.".into());
    }
    Ok(id)
}

fn note(text: impl Into<String>) -> R {
    Ok(json!({ "note": text.into() }))
}

fn quiet(cmd: &mut Command) -> bool {
    cmd.stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn proc_alive(name: &str) -> bool {
    quiet(Command::new("pgrep").args(["-f", name]))
}

fn game_running() -> bool {
    proc_alive("RaidGame-Win64-Shipping")
}

#[cfg(unix)]
use pve_gui::main_game_running;
#[cfg(not(unix))]
use self::game_running as main_game_running;

fn pid_alive(pid: u32) -> bool {
    quiet(Command::new("kill").args(["-0", &pid.to_string()]))
}

fn server_pid(root: &Path) -> Option<u32> {
    read(root, "backend/server.pid").parse().ok().filter(|p| pid_alive(*p))
}

fn settings(root: &Path) -> Value {
    serde_json::from_str(&read(root, "config/settings.json")).unwrap_or_else(|_| json!({}))
}

fn port(st: &Value, key: &str, default: u16) -> u16 {
    match &st["ports"][key] {
        Value::String(s) => s.parse().unwrap_or(default),
        v => v.as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(default),
    }
}

/// The address the game is pointed at, as host:port.
fn backend(st: &Value) -> String {
    match st["backend"].as_str().map(str::trim) {
        Some(a) if !a.is_empty() => a.to_string(),
        _ => format!("127.0.0.1:{}", port(st, "socket", 7350)),
    }
}

fn is_local(address: &str) -> bool {
    let host = address.rsplit_once(':').map_or(address, |(h, _)| h);
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

fn connect(address: &str) -> Result<u128, String> {
    let at = address
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or_else(|| format!("{address} is not an address like 192.168.1.20:7350."))?;
    let start = Instant::now();
    TcpStream::connect_timeout(&at, Duration::from_secs(3)).map_err(|_| format!("Nothing answers at {address}."))?;
    Ok(start.elapsed().as_millis())
}

fn open(target: &str) -> Result<(), String> {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("explorer");
        c.arg(target);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        c
    };
    cmd.stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't open {target}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn good_address(addr: &str) -> bool {
    !addr.is_empty() && !addr.chars().any(|c| c.is_whitespace() || matches!(c, '?' | '/' | '\\'))
}

/// This PC's network addresses: `hostname -I` where it has that, else the one the default route would use
/// (a UDP "connect" picks it and sends nothing).
fn local_addresses() -> Vec<String> {
    let mut found: Vec<String> = Command::new("hostname")
        .arg("-I")
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
        .split_whitespace()
        .filter(|ip| !ip.starts_with("127.") && !ip.starts_with("169.254."))
        .map(str::to_string)
        .collect();
    if found.is_empty() {
        let route = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        });
        found.extend(route.ok().map(|a| a.ip().to_string()).filter(|ip| !ip.starts_with("127.") && ip != "0.0.0.0"));
    }
    found
}

/// The `[Name]` blocks of the raid condition files; a later file's block replaces an earlier one's.
fn conditions(root: &Path) -> Vec<Value> {
    let mut out = vec![json!({"name": "Normal", "about": "The usual raid.", "maps": []})];
    for file in ["config/raid_conditions.txt", "config/my_raid_conditions.txt"] {
        let mut current: Option<usize> = None;
        for line in read(root, file).lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let block = json!({"name": name, "about": "", "maps": []});
                current = Some(match out.iter().position(|c| c["name"] == name) {
                    Some(i) => {
                        out[i] = block;
                        i
                    }
                    None => {
                        out.push(block);
                        out.len() - 1
                    }
                });
            } else if let (Some(i), Some((k, v))) = (current, line.split_once('=')) {
                match k.trim() {
                    "about" => out[i]["about"] = json!(v.trim()),
                    "map" | "maps" => out[i]["maps"] = json!(v.split(',').map(str::trim).collect::<Vec<_>>()),
                    _ => {}
                }
            }
        }
    }
    out
}

fn saves_list(root: &Path) -> Result<Value, String> {
    let active = read(root, "backend/active_save.txt");
    let list: Vec<Value> = saves::listing(root)?
        .iter()
        .map(|s| {
            json!({"id": s.id, "name": s.name, "cash": s.cash, "xp": s.xp, "items": s.items,
                "rows": s.stash_rows, "played": saves::day_string(s.played), "can_undo": s.can_undo,
                "damaged": s.damaged, "active": s.id == active})
        })
        .collect();
    Ok(json!(list))
}

fn protons() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    for lib in art::libraries() {
        for base in ["steamapps/common", "compatibilitytools.d"] {
            let Ok(dirs) = std::fs::read_dir(lib.join(base)) else { continue };
            for dir in dirs.flatten().map(|e| e.path()).filter(|p| p.join("proton").is_file()) {
                let real = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
                if !seen.contains(&real) {
                    seen.push(real);
                    found.push((dir.file_name().unwrap_or_default().to_string_lossy().to_string(), dir));
                }
            }
        }
    }
    found.sort_by_key(|(n, _)| n.to_lowercase());
    found
}

/// Where downloaded builds go: the first Steam folder's compatibilitytools.d, which the list reads.
fn tools_dir() -> Result<PathBuf, String> {
    let libs = art::libraries();
    libs.iter()
        .map(|l| l.join("compatibilitytools.d"))
        .find(|d| d.is_dir())
        .or_else(|| libs.iter().find(|l| l.join("steamapps").is_dir()).map(|l| l.join("compatibilitytools.d")))
        .ok_or_else(|| "No Steam folder was found to put Proton builds in.".to_string())
}

/// Only builds in a compatibilitytools.d can be removed; Steam looks after its own.
fn removable(build: &Path) -> bool {
    build.parent().and_then(Path::file_name).is_some_and(|n| n == "compatibilitytools.d")
}

/// The repo records Marauders running on Proton-Wineland (docs/PLAYTEST.md), and on no other by version.
fn tested(name: &str) -> bool {
    name.to_lowercase().contains("wineland")
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// The saved variables and arguments (config/linux_presets.json); a few to start with, until the first change.
/// The example variables are ones Proton's own launch script reads.
fn library(root: &Path) -> Vec<Value> {
    if let Ok(Value::Array(list)) = serde_json::from_str(&read(root, "config/linux_presets.json")) {
        return list;
    }
    [("Quiet Wine log", "env", "WINEDEBUG=-all"), ("Write a Proton log", "env", "PROTON_LOG=1"),
     ("OpenGL instead of Vulkan (WineD3D)", "env", "PROTON_USE_WINED3D=1"), ("Run in a window", "arg", "-windowed")]
        .iter()
        .map(|(name, kind, value)| json!({"name": name, "kind": kind, "value": value, "proton": ""}))
        .collect()
}

fn save_library(root: &Path, list: &[Value]) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    write(root, "config/linux_presets.json", &(pretty + "\n"))
}

/// One entry of the library, as the screen sends it.
fn library_entry(args: &Value) -> Result<Value, String> {
    let (name, kind, value) = (text(args, "name"), text(args, "kind"), text(args, "value"));
    if name.is_empty() || value.is_empty() {
        return Err("Give it a name and a value.".into());
    }
    if value.contains('\n') {
        return Err("One variable or argument a line.".into());
    }
    match kind {
        "env" => match parse_env_lines(value).first() {
            Some((k, _)) if !k.is_empty() && !k.contains(char::is_whitespace) => {
                if protected(k) {
                    return Err(format!("{k} is set by the launcher."));
                }
            }
            _ => return Err("A variable is written NAME=value.".into()),
        },
        "arg" => {}
        _ => return Err("It is either a variable or a launch argument.".into()),
    }
    Ok(json!({"name": name, "kind": kind, "value": value, "proton": text(args, "proton")}))
}

impl Launcher {
    fn proton_releases(&self, id: &str) -> R {
        let source = proton::SOURCES.iter().find(|s| s.id == id).ok_or("No such source.")?;
        let list = proton::releases(source)?;
        let builds: Vec<(String, String)> = protons()
            .into_iter()
            .map(|(name, dir)| (name, std::fs::read_to_string(dir.join("version")).unwrap_or_default()))
            .collect();
        let shown: Vec<Value> = list
            .iter()
            .map(|r| {
                json!({"tag": r.tag, "file": r.name, "size": r.size, "date": r.date, "tested": tested(&r.tag),
                    "check": match r.sum { proton::Sum::Sha256(_) => "SHA-256", proton::Sum::Sha512At(_) => "SHA-512" },
                    "installed": builds.iter().any(|(n, v)| proton::is_installed(r, n, v))})
            })
            .collect();
        lock(&self.releases).insert(id.to_string(), list);
        Ok(json!({"releases": shown, "from": source.from}))
    }

    fn proton_install(&self, id: &str, tag: &str) -> R {
        let release = lock(&self.releases)
            .get(id)
            .and_then(|list| list.iter().find(|r| r.tag == tag).cloned())
            .ok_or("Show the releases again, then pick one.")?;
        let tools = tools_dir()?;
        std::fs::create_dir_all(&tools).map_err(|e| format!("Couldn't make {}: {e}", tools.display()))?;
        proton::sweep(&tools);
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut job = lock(&self.job);
            if job.active {
                return Err("A download is already under way.".into());
            }
            *job = Job { active: true, name: release.tag.clone(), stage: "Starting".into(), total: release.size, cancel: cancel.clone(), ..Job::default() };
        }
        let this = self.job.clone();
        std::thread::spawn(move || {
            let got = proton::install(&release, &tools, &cancel, &|stage, done| {
                let mut job = lock(&this);
                job.stage = stage.to_string();
                job.done = done;
            });
            let mut job = lock(&this);
            job.active = false;
            match got {
                Ok(dir) => job.stage = format!("Installed in {}", dir.display()),
                Err(e) => {
                    job.stage = "Not installed".into();
                    job.error = e;
                }
            }
        });
        note(format!("Downloading {tag}."))
    }

    fn proton_remove(&self, path: &str) -> R {
        if game_running() {
            return Err("Close the game first.".into());
        }
        let (name, dir) = protons()
            .into_iter()
            .find(|(_, p)| p.as_os_str() == path && removable(p))
            .ok_or("That build is not one this page can remove.")?;
        let link = std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink());
        let gone = if link { std::fs::remove_file(&dir) } else { std::fs::remove_dir_all(&dir) };
        gone.map_err(|e| format!("Couldn't remove {name}: {e}"))?;
        note(format!("Removed {name}."))
    }
}

fn mod_enabled(body: &str, name: &str) -> bool {
    body.lines().any(|l| l.split_once(':').is_some_and(|(n, v)| n.trim() == name && v.trim() == "1"))
}

fn set_mod(root: &Path, name: &str, on: bool) -> Result<(), String> {
    let body = std::fs::read_to_string(root.join("config/mods.txt")).map_err(|e| format!("config/mods.txt: {e}"))?;
    let new = format!("{name} : {}", u8::from(on));
    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    match lines.iter().position(|l| l.split_once(':').is_some_and(|(n, _)| n.trim() == name)) {
        Some(i) => lines[i] = new,
        None => {
            let at = lines.iter().position(|l| l.trim_start().starts_with(';')).unwrap_or(lines.len());
            lines.insert(at, new);
        }
    }
    write(root, "config/mods.txt", &(lines.join("\n") + "\n"))
}

fn install_latest(root: &Path) -> Result<String, String> {
    let latest = update::latest().ok_or("Update check failed: offline, or GitHub didn't answer.")?;
    let have = update::installed(root).ok_or("This is a development checkout: there is no installed build to update.")?;
    if !update::newer(&latest.rel, &have) {
        return Ok(format!("Installed {have} is already the newest build."));
    }
    let dest = std::env::temp_dir().join(format!("pve-update-{}", std::process::id()));
    let version = update::download_update(&latest, &dest, root)
        .and_then(|zips| update::install(&zips, root))
        .map_err(|e| format!("Install failed (anything replaced was restored): {e}"))?;
    let _ = std::fs::remove_dir_all(&dest);
    Ok(format!("Installed {}. Restart the launcher to run it.", version.unwrap_or(latest.rel.tag)))
}

/// A program beside this one, as the build puts them.
fn sibling(name: &str) -> Result<PathBuf, String> {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))))
        .filter(|p| p.is_file())
        .ok_or_else(|| format!("The {name} program is not next to this window: build it too."))
}

impl Launcher {
    pub fn new(root: PathBuf) -> Self {
        Self { root, play: Default::default(), job: Default::default(), releases: Default::default() }
    }

    /// The system title bar is hidden unless config/decorations.txt asks for it.
    pub fn frame(&self) -> bool {
        read(&self.root, "config/decorations.txt") == "frame"
    }

    pub fn set_frame(&self, on: bool) -> Result<(), String> {
        write(&self.root, "config/decorations.txt", if on { "frame\n" } else { "none\n" })
    }

    fn play_state(&self) -> std::sync::MutexGuard<'_, Play> {
        self.play.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// PLAY hands off to pve-launcher, which builds the game copy, starts the stand-in and runs the game.
    fn launch(&self) -> Result<(), String> {
        if main_game_running() {
            return Err("The game is already running: one at a time.".into());
        }
        if game_running() {
            return Err("The second copy is still open: close it first (both use the same game files).".into());
        }
        let mut play = self.play_state();
        if play.running {
            return Err("The launcher is already starting the game.".into());
        }
        let mut child = Command::new(sibling("pve-launcher")?)
            .arg("run")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start pve-launcher: {e}"))?;
        *play = Play { running: true, note: String::new() };
        drop(play);
        let this = self.clone();
        std::thread::spawn(move || {
            let code = child.wait().map(|s| s.code()).unwrap_or(None);
            let log = read(&this.root, "backend/linux_launch.log");
            let last = log.lines().last().unwrap_or("").to_string();
            let note = match code {
                Some(0) => "The game has closed.".to_string(),
                _ => format!("The launcher stopped with a problem. {last}"),
            };
            *this.play_state() = Play { running: false, note };
        });
        Ok(())
    }

    pub fn call(&self, op: &str, args: &Value) -> R {
        let root = self.root.as_path();
        match op {
            "status" => {
                let st = settings(root);
                let address = backend(&st);
                let play = self.play_state();
                Ok(json!({
                    "game": main_game_running(),
                    "launching": play.running,
                    "play_note": play.note,
                    "local": is_local(&address),
                    // asked for only now and then: a server writes every connection into its log
                    "up": args["probe"].as_bool().unwrap_or(false).then(|| connect(&address).is_ok()),
                    "address": address,
                    "version": update::installed(root).unwrap_or_else(|| "dev".into()),
                }))
            }
            "open_log" => {
                let path = match text(args, "which") {
                    "native" => pve_gui::played_game(root)
                        .ok_or("No game folder is known yet.")?
                        .join("RaidGame/Binaries/Win64/pvecp_native.log"),
                    "launch" => root.join("backend/linux_launch.log"),
                    "live" => pve_gui::played_game(root)
                        .ok_or("No game folder is known yet.")?
                        .join("RaidGame/Binaries/Win64/UE4SS.log"),
                    "joiner" => root.join(format!("backend/joiner{}_launch.log", player(args))),
                    "server" => root.join("backend/server.log"),
                    _ => root.join("backend/last_game.log"),
                };
                if !path.is_file() {
                    return Err(format!("There is no log yet at {}.", path.display()));
                }
                open(&path.to_string_lossy())?;
                note(format!("Opening {}", path.display()))
            }

            // ---- raid
            "raid" => {
                let pictures: Vec<String> =
                    art::pictures(root, &art::steam_roots()).into_iter().map(|p| p.name).collect();
                let chosen: Value =
                    serde_json::from_str(&read(root, "config/artwork.json")).unwrap_or_else(|_| json!({}));
                let condition = read(root, "config/raid_condition.txt");
                let maps: Vec<Value> = MAPS
                    .iter()
                    .map(|(id, name, kind, stations)| {
                        let stations: Vec<Value> =
                            stations.iter().map(|(n, plan)| json!({"name": n, "plan": plan})).collect();
                        json!({"id": id, "name": name, "kind": kind, "stations": stations})
                    })
                    .collect();
                Ok(json!({
                    "saves": saves_list(root)?,
                    "conditions": conditions(root),
                    "condition": if condition.is_empty() { "Normal".into() } else { condition },
                    "maps": maps,
                    "map": read(root, "config/raid_map.txt"),
                    "host": read(root, "config/coop_host.txt") == "on",
                    "pictures": pictures,
                    "store_art": art::store_art(root),
                    "art": chosen,
                }))
            }
            "art_set" => {
                write(root, "config/artwork.json", &format!("{}\n", json!({"rotate": args["rotate"], "pick": args["pick"]})))?;
                note("")
            }
            "store_art" => {
                let on = args["on"].as_bool().unwrap_or(true);
                write(root, "config/store_art.txt", if on { "on\n" } else { "off\n" })?;
                if on {
                    art::fetch_store(root);
                }
                note(if on { "The store's screenshots are used." } else { "The store's screenshots are not fetched or shown." })
            }
            "condition_set" => {
                let name = text(args, "name");
                if !conditions(root).iter().any(|c| c["name"] == name) {
                    return Err("No such raid condition.".into());
                }
                if name == "Normal" {
                    let _ = std::fs::remove_file(root.join("config/raid_condition.txt"));
                } else {
                    write(root, "config/raid_condition.txt", &format!("{name}\n"))?;
                }
                note(format!("Raid conditions: {name}."))
            }
            "map_set" => {
                let id = text(args, "id");
                if id.is_empty() {
                    let _ = std::fs::remove_file(root.join("config/raid_map.txt"));
                    return note("A random map each raid.");
                }
                let map = MAPS.iter().find(|m| m.0 == id).ok_or("No such map.")?;
                write(root, "config/raid_map.txt", &format!("{id}\n"))?;
                note(format!("Next raid: {}.", map.1))
            }
            "play" => {
                // a join left over from a try that failed would be made now
                let _ = std::fs::remove_file(root.join("config/coop_join.txt"));
                self.launch()?;
                note("Launcher started: the stand-in server, your save, then the game.")
            }

            // ---- saves
            "saves" => saves_list(root),
            "save_new" => {
                let name = match text(args, "name") {
                    "" => "New save",
                    n => n,
                };
                let rows = args["rows"].as_i64().unwrap_or(15) as i32;
                let id = saves::create(
                    root,
                    name,
                    args["gear"].as_bool().unwrap_or(false),
                    args["money"].as_bool().unwrap_or(false),
                    rows,
                )?;
                note(format!("Save '{id}' created."))
            }
            "save_use" => {
                saves::activate(root, sid(args)?)?;
                note("That is the save PLAY uses next.")
            }
            "save_rename" => {
                let name = text(args, "name");
                if name.is_empty() {
                    return Err("The name can't be empty.".into());
                }
                saves::rename(root, sid(args)?, name)?;
                note(format!("Renamed to '{name}'."))
            }
            "save_copy" => note(format!("'{}' copied.", saves::copy(root, sid(args)?)?)),
            "save_export" => {
                let path = saves::export(root, sid(args)?, None)?;
                note(format!("Backup written to {}", path.display()))
            }
            "save_delete" => {
                saves::delete(root, sid(args)?)?;
                note("Save deleted.")
            }
            "save_undo" => {
                saves::undo_last_raid(root, sid(args)?)?;
                note("Back to how it was when the last raid started.")
            }
            "save_import" => {
                let path = text(args, "path");
                if path.is_empty() {
                    return Err("Enter the path of the zip or folder.".into());
                }
                let names = saves::import_from(root, Path::new(path))?;
                note(if names.is_empty() { "No saves found there.".into() } else { format!("Imported: {}", names.join(", ")) })
            }

            // ---- server
            "server" => {
                let st = settings(root);
                let address = backend(&st);
                let remote_saves = read(root, "config/save_authority.txt") == "remote";
                let mode = if is_local(&address) { "local" } else if remote_saves { "own" } else { "friend" };
                Ok(json!({
                    "mode": mode,
                    "address": address,
                    "remote_saves": remote_saves,
                    "socket": port(&st, "socket", 7350),
                    "console": port(&st, "console", 7351),
                    "punch": port(&st, "punch", 7352),
                    "pid": server_pid(root),
                }))
            }
            "server_save" => {
                let number = |key: &str| {
                    args[key]
                        .as_u64()
                        .or_else(|| args[key].as_str().and_then(|s| s.trim().parse().ok()))
                        .filter(|p| (1..=65535).contains(p))
                        .ok_or("Ports must be whole numbers between 1 and 65535.")
                };
                let (socket, console, punch) = (number("socket")?, number("console")?, number("punch")?);
                let mode = text(args, "mode");
                let address = match mode {
                    "local" => format!("127.0.0.1:{socket}"),
                    _ => {
                        let a = text(args, "address");
                        if !good_address(a) || is_local(a) {
                            return Err("Type the other machine's address, like 192.168.1.20:7350.".into());
                        }
                        a.to_string()
                    }
                };
                let mut st = settings(root);
                st["backend"] = json!(address);
                st["ports"] = json!({"socket": socket, "console": console, "punch": punch});
                let pretty = serde_json::to_string_pretty(&st).map_err(|e| e.to_string())?;
                write(root, "config/settings.json", &format!("{pretty}\n"))?;
                let authority = if mode == "own" { "remote\n" } else { "local\n" };
                write(root, "config/save_authority.txt", authority)?;
                note("Saved. The game reads the address the next time it starts.")
            }
            "server_test" => {
                let address = text(args, "address");
                Ok(json!({"address": address, "ms": connect(address)?}))
            }
            "server_start" => self.start_server(),
            "server_stop" => {
                let pid = server_pid(root).ok_or("No server started from here is running.")?;
                quiet(Command::new("kill").args(["-15", &pid.to_string()]));
                let _ = std::fs::remove_file(root.join("backend/server.pid"));
                note(format!("Server stopped (was process {pid})."))
            }
            "dashboard" => {
                let st = settings(root);
                let address = backend(&st);
                let host = address.rsplit_once(':').map_or(address.as_str(), |(h, _)| h);
                let url = format!("http://{host}:{}/", port(&st, "console", 7351));
                open(&url)?;
                note(format!("Opening {url}"))
            }

            // ---- account
            "account" => {
                let own = account::player_root(root, args["player"].as_u64().unwrap_or(1))?;
                let (signed, why) = account::refresh(&own);
                let signed = signed.or_else(|| account::status(&own));
                Ok(json!({"server": account::server_url(&own), "signed": signed, "note": why}))
            }
            "sign_in" | "sign_up" => {
                // the second copy is on the first one's server
                let n = args["player"].as_u64().unwrap_or(1);
                if n < 2 {
                    account::set_server_url(root, text(args, "server"))?;
                }
                let own = account::player_root(root, n)?;
                let call = if op == "sign_up" { account::sign_up } else { account::sign_in };
                let signed = call(&own, text(args, "name"), args["password"].as_str().unwrap_or(""))?;
                note(format!("Signed in as {}.", signed.username))
            }
            "password" => {
                let new = args["new"].as_str().unwrap_or("");
                if new != args["again"].as_str().unwrap_or("") {
                    return Err("The two new passwords differ.".into());
                }
                let own = account::player_root(root, args["player"].as_u64().unwrap_or(1))?;
                account::change_password(&own, args["old"].as_str().unwrap_or(""), new)?;
                note("Password changed.")
            }
            "sign_out" => {
                account::sign_out(&account::player_root(root, args["player"].as_u64().unwrap_or(1))?);
                note("Signed out.")
            }

            // ---- co-op
            "coop" => {
                let addresses = local_addresses();
                Ok(json!({
                    "host": read(root, "config/coop_host.txt") == "on",
                    "last": read(root, "config/coop_last.txt"),
                    "addresses": addresses,
                }))
            }
            "coop_host" => {
                let on = args["on"].as_bool().unwrap_or(false);
                write(root, "config/coop_host.txt", if on { "on\n" } else { "off\n" })?;
                note(if on { "Hosting on: your raids accept joins." } else { "Hosting off." })
            }
            "coop_join" => {
                let addr = text(args, "address");
                if !good_address(addr) {
                    return Err("Type your friend's address, like 192.168.1.20 or 10.147.17.5:7777.".into());
                }
                write(root, "config/coop_last.txt", &format!("{addr}\n"))?;
                write(root, "config/coop_join.txt", &format!("{addr}\n"))?;
                self.launch()?;
                note(format!("Joining {addr}: the game connects once its menu is up."))
            }
            "second_copy" => {
                if !main_game_running() {
                    return Err("Start your raid first (Play, with hosting on), then start the second copy.".into());
                }
                let addr = text(args, "address");
                if !good_address(addr) {
                    return Err("Type the host's address, like 127.0.0.1 or 192.168.1.20.".into());
                }
                let n = player(args);
                let size = |key: &str, d: u64| args[key].as_u64().unwrap_or(d).clamp(640, 7680).to_string();
                let mut child = Command::new(sibling("pve-launcher")?)
                    .args(["second", "--player", &n.to_string(), "--addr", addr])
                    .args(["--resx", &size("width", 960), "--resy", &size("height", 620)])
                    .current_dir(root)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| format!("Couldn't start the second copy: {e}"))?;
                std::thread::spawn(move || child.wait());
                note(format!("Second copy starting (player {n}). Log: backend/joiner{n}_launch.log"))
            }

            // ---- game files
            "files" => {
                let game = find_game(&art::steam_roots(), "1789480")
                    .map(|g| (g.dir, g.build_id))
                    .or_else(|| {
                        let dir = PathBuf::from(read(root, "config/game_path.txt"));
                        dir.join(EXE_REL).is_file().then(|| (dir, String::new()))
                    });
                let copy = read(root, "config/game_copy.txt");
                let built = !copy.is_empty() && copy_source(&root.join(&copy)).is_some();
                Ok(json!({
                    "steam": game.as_ref().map(|g| g.0.display().to_string()),
                    "build": game.map(|g| g.1),
                    "copy": copy,
                    "built": built,
                    "player": read(root, "config/player_id.txt"),
                    "version": update::installed(root).unwrap_or_else(|| "dev".into()),
                }))
            }
            "rebuild_copy" => {
                let out = Command::new(sibling("pve-launcher")?)
                    .arg("copy")
                    .output()
                    .map_err(|e| format!("Couldn't start pve-launcher: {e}"))?;
                let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if out.status.success() { note(said) } else { Err(said) }
            }
            "update_check" => {
                let latest = update::latest().ok_or("No update check: offline, or GitHub didn't answer.")?;
                note(match update::installed(root) {
                    Some(have) if update::newer(&latest.rel, &have) => {
                        format!("Installed {have}; {} is out.", latest.rel.tag)
                    }
                    Some(have) => format!("Installed {have}: you are on the newest build."),
                    None => format!("This is a development checkout (no build number); latest is {}.", latest.rel.tag),
                })
            }
            "update_install" => note(install_latest(root)?),
            "report" => {
                let active = read(root, "backend/active_save.txt");
                let save = (!active.is_empty()).then(|| root.join("backend/saves").join(active));
                let game = pve_gui::played_game(root);
                let (path, files) = pve_gui::report::build(root, game.as_deref(), save.as_deref(), true, None)?;
                note(format!("Report zip ready: {} ({} files)", path.display(), files.len()))
            }

            // ---- linux
            "linux" => {
                let found = protons();
                let mut chosen = read(root, "config/linux_proton.txt");
                if chosen.is_empty() {
                    chosen = found.first().map(|(_, p)| p.display().to_string()).unwrap_or_default();
                }
                let same = |a: &Path, b: &str| std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok();
                let list: Vec<Value> = found
                    .iter()
                    .map(|(n, p)| json!({"name": n, "path": p, "chosen": same(p, &chosen), "removable": removable(p), "tested": tested(n)}))
                    .collect();
                let toggles = read(root, "config/linux_toggles.txt");
                let switch = |name| toggled(&toggles, name);
                Ok(json!({
                    "protons": list,
                    "library": library(root),
                    "sources": proton::SOURCES.iter().map(|s| json!({"id": s.id, "label": s.label, "from": s.from})).collect::<Vec<_>>(),
                    "tools": tools_dir().ok(),
                    "toggles": {"mangohud": switch("mangohud"), "gamemode": switch("gamemode"), "wayland": switch("wayland")},
                    "has": {"mangohud": on_path("mangohud"), "gamemode": on_path("gamemoderun")},
                    "proton": chosen,
                    "prefix": read(root, "config/linux_prefix.txt"),
                    "args": read(root, "config/linux_launch_args.txt"),
                    "env": read(root, "config/linux_env.txt"),
                }))
            }
            "linux_save" => {
                let env = args["env"].as_str().unwrap_or("");
                if let Some(bad) = env.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#') && !l.contains('=')) {
                    return Err(format!("This environment line has no '=': {bad}"));
                }
                // PROTON_DISABLE_LSTEAMCLIENT=1 may be in the file already; the launcher sets it either way
                if let Some((k, _)) = parse_env_lines(env).iter().find(|(k, v)| protected(k) && !(k == "PROTON_DISABLE_LSTEAMCLIENT" && v == "1")) {
                    return Err(format!("{k} is set by the launcher and cannot be changed here."));
                }
                let toggles: String = ["mangohud", "gamemode", "wayland"]
                    .iter()
                    .filter(|n| args["toggles"][**n].as_bool().unwrap_or(false))
                    .map(|n| format!("{n}\n"))
                    .collect();
                write(root, "config/linux_toggles.txt", &toggles)?;
                write(root, "config/linux_proton.txt", &format!("{}\n", text(args, "proton")))?;
                write(root, "config/linux_prefix.txt", &format!("{}\n", text(args, "prefix")))?;
                write(root, "config/linux_launch_args.txt", &format!("{}\n", text(args, "args")))?;
                write(root, "config/linux_env.txt", env)?;
                note("Linux settings saved.")
            }

            "proton_releases" => self.proton_releases(text(args, "source")),
            "proton_install" => self.proton_install(text(args, "source"), text(args, "tag")),
            "proton_job" => {
                let j = lock(&self.job);
                Ok(json!({"active": j.active, "name": j.name, "stage": j.stage, "done": j.done, "total": j.total, "error": j.error}))
            }
            "proton_cancel" => {
                lock(&self.job).cancel.store(true, Ordering::Relaxed);
                note("Cancelling.")
            }
            "proton_remove" => self.proton_remove(text(args, "path")),
            "lib_save" => {
                let entry = library_entry(args)?;
                let mut list = library(root);
                match args["i"].as_u64().map(|i| i as usize) {
                    Some(i) if i < list.len() => list[i] = entry,
                    _ => list.push(entry),
                }
                save_library(root, &list)?;
                note("Saved to your list.")
            }
            "lib_delete" => {
                let mut list = library(root);
                let i = args["i"].as_u64().map(|i| i as usize).filter(|i| *i < list.len()).ok_or("No such entry.")?;
                list.remove(i);
                save_library(root, &list)?;
                note("Removed from your list.")
            }

            // ---- mods (developer tools)
            "mods" => {
                let body = read(root, "config/mods.txt");
                let mods: Vec<Value> = DEV_MODS
                    .iter()
                    .map(|(n, about)| json!({"name": n, "about": about, "on": mod_enabled(&body, n)}))
                    .collect();
                let keys: Value = serde_json::from_str(&read(root, "config/overlay_keys.json")).unwrap_or_default();
                let pick = |field: &str, i: usize, d: &str| keys[field][i].as_str().unwrap_or(d).to_string();
                Ok(json!({
                    "mods": mods,
                    "keys": [pick("overlay_primary", 0, "shift"), pick("overlay_primary", 1, "tab"), pick("overlay_secondary", 0, "backslash")],
                }))
            }
            "mod_set" => {
                let name = text(args, "name");
                if !DEV_MODS.iter().any(|m| m.0 == name) {
                    return Err("No such mod.".into());
                }
                let on = args["on"].as_bool().unwrap_or(false);
                set_mod(root, name, on)?;
                note(format!("{name} {}. It takes effect the next time the game starts.", if on { "on" } else { "off" }))
            }
            "keys_set" => {
                let keys = json!({
                    "overlay_primary": [text(args, "modifier"), text(args, "key")],
                    "overlay_secondary": [text(args, "backup")],
                });
                let pretty = serde_json::to_string_pretty(&keys).map_err(|e| e.to_string())?;
                write(root, "config/overlay_keys.json", &(pretty + "\n"))?;
                note("Overlay keys saved. The overlay reads them when the game next starts.")
            }

            // ---- settings
            "settings" => Ok(self.options()),
            "option_set" => {
                let page = OptionsPage::new(root);
                let index = |list: &[&str]| list.iter().position(|v| *v == text(args, "value")).ok_or("No such choice.");
                let done = match text(args, "name") {
                    "length" => page.set_raid_length_index(index(RAID_LENGTHS)?),
                    "gate" => page.set_gate_time_index(index(GATE_TIMES)?),
                    "female" => page.set_female_share(args["value"].as_i64().unwrap_or(35) as i32),
                    "skip" => page.set_skip_intro(args["value"].as_bool().unwrap_or(false)),
                    "auto_raid" => page.arm_auto_raid(),
                    _ => return Err("No such setting.".into()),
                };
                done.map_err(|e| format!("Couldn't write it: {e}"))?;
                note("Saved: it takes effect from the next raid.")
            }
            "pve_set" => {
                let value = args["value"].as_f64().ok_or("Not a number.")?;
                OptionsPage::new(root).set_value(text(args, "id"), value).map_err(|e| format!("Couldn't write it: {e}"))?;
                note("Saved: it takes effect from the next raid.")
            }
            "preset_save" => {
                let name = text(args, "name");
                if name.is_empty() {
                    return Err("Give the preset a name.".into());
                }
                let page = OptionsPage::new(root);
                page.save_user_preset(name, &self.values(&page)).map_err(|e| format!("Couldn't save it: {e}"))?;
                note("Preset saved.")
            }
            "preset_load" => {
                let page = OptionsPage::new(root);
                let preset = page
                    .user_presets()
                    .into_iter()
                    .find(|p| p.name == text(args, "name"))
                    .ok_or("No such preset.")?;
                for (id, value) in &preset.values {
                    page.set_value(id, *value).map_err(|e| format!("Couldn't load it: {e}"))?;
                }
                note(format!("Preset '{}' loaded.", preset.name))
            }
            "preset_apply" => {
                let page = OptionsPage::new(root);
                let name = text(args, "name");
                if !page.preset_names().iter().any(|n| n == name) {
                    return Err("No such preset.".into());
                }
                page.apply_preset(name).map_err(|e| format!("Couldn't apply it: {e}"))?;
                note(format!("Preset '{name}' applied."))
            }
            _ => Err(format!("This launcher has no '{op}'.")),
        }
    }

    /// Every schema row's current value.
    fn values(&self, page: &OptionsPage) -> BTreeMap<String, f64> {
        let saved = page.values();
        page.tabs()
            .iter()
            .flat_map(|t| &t.rows)
            .map(|r| (r.id.clone(), saved.get(&r.id).copied().unwrap_or(r.default)))
            .collect()
    }

    fn options(&self) -> Value {
        let page = OptionsPage::new(&self.root);
        let values = self.values(&page);
        let tabs: Vec<Value> = page
            .tabs()
            .iter()
            .map(|t| {
                let rows: Vec<Value> = t
                    .rows
                    .iter()
                    .map(|r| {
                        json!({"id": r.id, "label": r.label, "help": r.help, "min": r.min, "max": r.max,
                            "step": r.step, "default": r.default, "value": values.get(&r.id)})
                    })
                    .collect();
                json!({"name": t.name, "rows": rows})
            })
            .collect();
        json!({
            "lengths": RAID_LENGTHS,
            "gates": GATE_TIMES,
            "length": RAID_LENGTHS[page.raid_length_index()],
            "gate": GATE_TIMES[page.gate_time_index()],
            "female": page.female_share(),
            "skip": page.skip_intro(),
            "tabs": tabs,
            "changed": page.changed_count(&values),
            "presets": page.user_presets().iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            "ai_presets": page.preset_names(),
            "frame": self.frame(),
        })
    }

    fn start_server(&self) -> R {
        let root = self.root.as_path();
        if let Some(pid) = server_pid(root) {
            return Err(format!("A server is already running (process {pid})."));
        }
        let st = settings(root);
        let socket = port(&st, "socket", 7350);
        let release = root.join("target/release/nakama-server");
        let bin = if release.is_file() { release } else { sibling("nakama-server")? };
        if TcpStream::connect(("127.0.0.1", socket)).is_ok() {
            return Err(format!("Something is already listening on port {socket}."));
        }
        let mut cmd = Command::new(bin);
        cmd.current_dir(root)
            .stdin(Stdio::null())
            .env_remove("LD_LIBRARY_PATH")
            .env("MARAUDERS_SOCKET_PORT", socket.to_string())
            .env("MARAUDERS_CONSOLE_PORT", port(&st, "console", 7351).to_string())
            .env("MARAUDERS_PUNCH_PORT", port(&st, "punch", 7352).to_string())
            .env("MARAUDERS_SAVE_STATE", root.join("backend/state.json"));
        if read(root, "config/save_authority.txt") == "remote" {
            cmd.env("MARAUDERS_SAVES_DIR", root.join("backend/saves"));
        }
        if let Some(id) = st["host_steam_id"].as_str() {
            cmd.env("MARAUDERS_HOST_STEAM_ID", id);
        }
        std::fs::create_dir_all(root.join("backend")).map_err(|e| e.to_string())?;
        match std::fs::OpenOptions::new().create(true).append(true).open(root.join("backend/server.log")) {
            Ok(log) => {
                cmd.stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?)).stderr(Stdio::from(log));
            }
            Err(_) => {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        let mut child = cmd.spawn().map_err(|e| format!("Couldn't start the server: {e}"))?;
        write(root, "backend/server.pid", &format!("{}\n", child.id()))?;
        std::thread::spawn(move || child.wait());
        note(format!("Server started on port {socket}. Log: backend/server.log"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher(name: &str) -> Launcher {
        let dir = std::env::temp_dir().join(format!("pve-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        Launcher::new(dir)
    }

    #[test]
    fn the_saved_list_and_switches_are_kept_and_the_launchers_variables_refused() {
        let l = launcher("linux");
        let seeded = library(&l.root).len();
        l.call("lib_save", &json!({"name": "HUD", "kind": "env", "value": "DXVK_HUD=fps", "proton": "X"})).unwrap();
        l.call("lib_delete", &json!({"i": 0})).unwrap();
        let list = library(&l.root);
        assert_eq!(list.len(), seeded);
        assert_eq!(list.last().unwrap()["proton"], "X");
        for bad in [json!({"name": "a", "kind": "env", "value": "PROTONPATH=/x"}), json!({"name": "a", "kind": "env", "value": "novalue"}), json!({"name": "", "kind": "arg", "value": "-x"})] {
            assert!(l.call("lib_save", &bad).is_err());
        }
        assert!(l.call("linux_save", &json!({"env": "WINEPREFIX=/x\n"})).is_err());
        assert!(l.call("linux_save", &json!({"env": "PROTON_DISABLE_LSTEAMCLIENT=0\n"})).is_err());
        l.call("linux_save", &json!({"env": "A=1\n", "toggles": {"wayland": true}})).unwrap();
        assert_eq!(read(&l.root, "config/linux_toggles.txt"), "wayland");
        assert!(l.call("proton_install", &json!({"source": "ge", "tag": "x"})).is_err());
        assert!(l.call("proton_remove", &json!({"path": "/tmp"})).is_err());
    }

    #[test]
    fn map_and_condition_are_written_the_way_the_mod_reads_them() {
        let l = launcher("raid");
        std::fs::write(
            l.root.join("config/raid_conditions.txt"),
            "# c\n[Hunted]\nabout = Everyone attacks.\nloot = 1.5\n[Minefield]\nmap = Space_Beta\n",
        )
        .unwrap();
        l.call("condition_set", &json!({"name": "Hunted"})).unwrap();
        assert_eq!(read(&l.root, "config/raid_condition.txt"), "Hunted");
        l.call("condition_set", &json!({"name": "Normal"})).unwrap();
        assert!(!l.root.join("config/raid_condition.txt").exists());
        assert!(l.call("condition_set", &json!({"name": "Nope"})).is_err());
        l.call("map_set", &json!({"id": "Space_Delta"})).unwrap();
        let raid = l.call("raid", &json!({})).unwrap();
        assert_eq!(raid["map"], "Space_Delta");
        assert_eq!(raid["conditions"][1]["about"], "Everyone attacks.");
        assert_eq!(raid["conditions"][2]["maps"][0], "Space_Beta");
        l.call("map_set", &json!({"id": ""})).unwrap();
        assert!(!l.root.join("config/raid_map.txt").exists());
    }

    #[test]
    fn the_server_screen_keeps_the_two_settings_it_stands_for() {
        let l = launcher("server");
        let save = |mode: &str, address: &str| {
            l.call("server_save", &json!({"mode": mode, "address": address, "socket": 8000, "console": "8001", "punch": 8002}))
        };
        save("own", "box.lan:7350").unwrap();
        let s = l.call("server", &json!({})).unwrap();
        assert_eq!((s["mode"].as_str(), s["address"].as_str(), s["console"].as_u64()), (Some("own"), Some("box.lan:7350"), Some(8001)));
        assert_eq!(read(&l.root, "config/save_authority.txt"), "remote");
        save("friend", "10.0.0.2:7350").unwrap();
        assert_eq!(read(&l.root, "config/save_authority.txt"), "local");
        save("local", "").unwrap();
        assert_eq!(l.call("server", &json!({})).unwrap()["address"], "127.0.0.1:8000");
        assert!(save("friend", "no spaces allowed").is_err());
        assert!(l.call("server_save", &json!({"mode": "local", "socket": 0, "console": 1, "punch": 2})).is_err());
    }

    #[test]
    fn mods_env_lines_and_save_names_are_checked() {
        let l = launcher("mods");
        std::fs::write(l.root.join("config/mods.txt"), "PveOverlay : 0\n; keys\nKeybinds : 1\n").unwrap();
        l.call("mod_set", &json!({"name": "PveOverlay", "on": true})).unwrap();
        l.call("mod_set", &json!({"name": "ConsoleEnablerMod", "on": true})).unwrap();
        assert_eq!(read(&l.root, "config/mods.txt"), "PveOverlay : 1\nConsoleEnablerMod : 1\n; keys\nKeybinds : 1");
        assert!(l.call("linux_save", &json!({"env": "BROKEN"})).is_err());
        assert!(l.call("save_delete", &json!({"id": "../config"})).is_err());
        assert!(l.call("save_delete", &json!({"id": ""})).is_err());
    }
}
