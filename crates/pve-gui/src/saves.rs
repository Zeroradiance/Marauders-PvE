// Save slots for the offline game — a Rust port of launcher/saves.py, same on-disk contracts.
//
// A save is backend/saves/<id>/ with state.json (the stand-in's account) and meta.json. The stand-in
// always works on backend/state.json: Use copies the chosen save there and writes backend/active_save.txt;
// settle() puts a finished game back in its slot. File names, item strings and meta keys match the
// Python original so saves made by either side are interchangeable.

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

pub const STASH_W: i32 = 10;
pub const STASH_H: i32 = 15;
// The game indexes stash cells with a byte, so past 256 cells (25 full rows) slots wrap onto the
// top rows: wrong drop highlights and clashing spaces. 25 is the most.
pub const STASH_MIN: i32 = 10;
pub const STASH_MAX: i32 = 25;
pub const START_CASH: i64 = 0;
pub const NEW_PLAYER_CASH: i64 = 65_000;
pub const CHEAT_CASH: i64 = 999_999_999;
const CONTRACT_DUE: i64 = 8 * 86_400;
const PUBLIC_USER: &str = "00000000-0000-0000-0000-000000000000";

pub type R<T> = Result<T, String>;

pub struct SaveInfo {
    pub id: String,
    pub name: String,
    pub cash: i64,
    pub xp: i64,
    pub items: usize,
    pub played: f64,
    pub stash_rows: i32,
    pub can_undo: bool,
    pub damaged: bool,
}

pub struct Item {
    pub w: i32,
    pub h: i32,
    pub dur: i64,
    pub kind: i32,
    pub stackable: bool,
    pub max: i64,
}

// ---- time --------------------------------------------------------------------------------------

pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

// Howard Hinnant's civil_from_days, so timestamps match the stand-in's without a chrono dep.
fn civil_from_days(z0: i64) -> (i64, i64, i64) {
    let z = z0 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn split_time(t: f64) -> (i64, i64, i64, i64, i64, i64) {
    let secs = t.floor() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn stamp_utc(t: f64) -> String {
    let (y, m, d, h, mi, s) = split_time(t);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn contract_time(t: f64) -> String {
    let (y, m, d, h, mi, s) = split_time(t);
    format!("{y:04}.{m:02}.{d:02}-{h:02}.{mi:02}.{s:02}")
}

pub fn day_string(t: f64) -> String {
    let (y, m, d, _, _, _) = split_time(t);
    format!("{y:04}-{m:02}-{d:02}")
}

// ---- files -------------------------------------------------------------------------------------

fn write_text(path: &Path, text: &str) -> R<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn write_json(path: &Path, v: &Value) -> R<()> {
    write_text(path, &v.to_string())
}

fn read_json(path: &Path) -> R<Value> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn copy_atomic(src: &Path, dst: &Path) -> R<()> {
    let tmp = dst.with_extension("tmp");
    std::fs::copy(src, &tmp).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dst).map_err(|e| e.to_string())
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn rand_hex() -> String {
    let base = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let x = base
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(n)
        .wrapping_add(1_442_695_040_888_963_407);
    let y = x
        .wrapping_mul(2_862_933_555_777_941_757)
        .rotate_left(17)
        ^ x;
    format!("{:016x}{:016x}", x >> 32 ^ y, y.wrapping_mul(6_364_136_223_846_793_005))
}

fn home() -> PathBuf {
    std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

// ---- items + grid ------------------------------------------------------------------------------

pub fn load_items(root: &Path) -> R<BTreeMap<String, Item>> {
    let v = read_json(&root.join("assets/saves/items.json"))?;
    let mut out = BTreeMap::new();
    for (row, it) in v.as_object().ok_or("items.json is not an object")? {
        out.insert(
            row.clone(),
            Item {
                w: it["w"].as_i64().unwrap_or(1) as i32,
                h: it["h"].as_i64().unwrap_or(1) as i32,
                dur: it["dur"].as_i64().unwrap_or(0),
                kind: it["type"].as_i64().unwrap_or(0) as i32,
                stackable: it["stackable"].as_i64().unwrap_or(0) != 0 || it["stackable"].as_bool().unwrap_or(false),
                max: it["max"].as_i64().unwrap_or(0),
            },
        );
    }
    Ok(out)
}

// The game's own stash string: id-row-stack-condition-column-row-rotated-container[-attachments].
fn parse_stash(text: &str) -> Option<(String, i32, i32)> {
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() >= 8 && parts[7] == "Stash" && !parts[0].is_empty() && parts[0].chars().all(|c| c.is_ascii_digit()) {
        let col = parts[4].parse().ok()?;
        let line = parts[5].parse().ok()?;
        Some((parts[1].to_string(), col, line))
    } else {
        None
    }
}

struct Grid {
    used: HashSet<(i32, i32)>,
    rows: i32,
}

impl Grid {
    fn from_state(s: &Value, items: &BTreeMap<String, Item>, rows: i32) -> Grid {
        let mut used = HashSet::new();
        let inv = s["storage"]["inventory"].as_object();
        for o in inv.map(|m| m.values()).into_iter().flatten() {
            let text = o["value"].as_str().unwrap_or("");
            if let Some((row, col, line)) = parse_stash(text) {
                let (w, h) = items
                    .get(&row)
                    .map(|it| (it.w.max(1), it.h.max(1)))
                    .unwrap_or((1, 1));
                for x in 0..w {
                    for y in 0..h {
                        used.insert((col + x, line + y));
                    }
                }
            }
        }
        Grid { used, rows }
    }

    // Fills left to right, top to bottom, the way you'd pack it by hand.
    fn place(&mut self, w: i32, h: i32) -> Option<(i32, i32)> {
        if h > self.rows || w > STASH_W {
            return None;
        }
        for line in 0..=self.rows - h {
            for col in 0..=STASH_W - w {
                let cells: Vec<(i32, i32)> = (0..w)
                    .flat_map(|x| (0..h).map(move |y| (col + x, line + y)))
                    .collect();
                if cells.iter().all(|c| !self.used.contains(c)) {
                    self.used.extend(cells);
                    return Some((col, line));
                }
            }
        }
        None
    }
}

fn item_key(s: &Value) -> String {
    loop {
        let h = rand_hex();
        let n = u32::from_str_radix(&h[..8], 16).unwrap_or(0) % 90_000_000 + 10_000_000;
        let k = n.to_string();
        let taken = s["storage"]
            .get("inventory")
            .and_then(|inv| inv.get(&k))
            .is_some();
        if !taken {
            return k;
        }
    }
}

fn inv_entry(key: &str, text: &str, equip: bool, uid: &str) -> Value {
    json!({
        "value": json!({"value": text, "equip": equip}).to_string(),
        "user_id": uid,
        "version": key,
        "create_time": "2026-01-01T00:00:00Z",
        "update_time": "2026-01-01T00:00:00Z",
        "permission_read": 1,
        "permission_write": 1
    })
}

fn add_item(s: &mut Value, row: &str, stack: i64, condition: i64, col: i32, line: i32, gun: bool) {
    let key = item_key(s);
    let mut text = format!("{key}-{row}-{stack}-{condition}-{col}-{line}-0-Stash");
    if gun {
        text += "-0!0!0!0!0!0!0";
    }
    let uid = s["user"]["id"].as_str().unwrap_or("").to_string();
    s["storage"]["inventory"]
        .as_object_mut()
        .expect("state has inventory")
        .insert(key.clone(), inv_entry(&key, &text, false, &uid));
}

fn put_item(s: &mut Value, grid: &mut Grid, items: &BTreeMap<String, Item>, row: &str, stack: Option<i64>) -> bool {
    let it = match items.get(row) {
        Some(it) => it,
        None => return false,
    };
    let spot = match grid.place(it.w.max(1), it.h.max(1)) {
        Some(s) => s,
        None => return false,
    };
    let stack = stack.unwrap_or_else(|| {
        if it.kind == 0 || it.kind == 1 || it.kind == 18 || it.stackable {
            it.max
        } else {
            1
        }
    });
    add_item(s, row, stack, it.dur, spot.0, spot.1, it.kind == 0 || it.kind == 1);
    true
}

// ---- state building (the stand-in's new_state, ported) -----------------------------------------

fn put(storage: &mut Map<String, Value>, col: &str, key: &str, value: &Value, owner: &str, t: &str) {
    let value_str = match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let (pr, pw) = if owner == PUBLIC_USER { (2, 0) } else { (1, 1) };
    storage
        .entry(col.to_string())
        .or_insert_with(|| json!({}));
    storage
        .get_mut(col)
        .and_then(|c| c.as_object_mut())
        .expect("collection is an object")
        .insert(
            key.to_string(),
            json!({
                "value": value_str, "user_id": owner, "version": rand_hex(),
                "create_time": t, "update_time": t,
                "permission_read": pr, "permission_write": pw
            }),
        );
}

fn seed_path(root: &Path) -> PathBuf {
    let capture = root.join("capture/seed/account.json");
    if capture.exists() {
        capture
    } else {
        root.join("backend/seed.json")
    }
}

pub fn new_state(root: &Path) -> R<Value> {
    let seed = read_json(&seed_path(root))?;
    let user = seed["account"]["user"].clone();
    let master = seed["rpcs"]["masterstartfunction"]["response"].clone();
    let uid = user["id"].as_str().ok_or("seed has no user id")?.to_string();
    let t = stamp_utc(now());
    let mut storage: Map<String, Value> = Map::new();
    for kv in master["playerstats"].as_array().into_iter().flatten() {
        put(
            &mut storage,
            "playerstats",
            kv["key"].as_str().unwrap_or(""),
            &kv["value"],
            &uid,
            &t,
        );
    }
    for kv in master["cosequip"].as_array().into_iter().flatten() {
        put(
            &mut storage,
            "cosequipped",
            kv["key"].as_str().unwrap_or(""),
            &kv["value"],
            &uid,
            &t,
        );
    }
    for (col, objs) in seed["storage"].as_object().into_iter().flatten() {
        let owner = if col == "public" { PUBLIC_USER } else { uid.as_str() };
        for (key, value) in objs.as_object().into_iter().flatten() {
            put(&mut storage, col, key, value, owner, &t);
        }
    }
    // Unclaimed gifts only: a claimed gift became an inventory item with the same key.
    for kv in master["gifts"].as_array().into_iter().flatten() {
        let key = kv["key"].as_str().unwrap_or("");
        let claimed = storage
            .get("inventory")
            .and_then(|inv| inv.get(key))
            .is_some();
        if !claimed {
            put(&mut storage, "gifts", key, &kv["value"], &uid, &t);
        }
    }
    let mut user = user;
    let meta = user["metadata"].clone();
    user["metadata"] = match &meta {
        Value::String(s) => serde_json::from_str(s).unwrap_or(json!({})),
        other => other.clone(),
    };
    let mut msub = Map::new();
    for k in ["messages", "prestige", "raidertime"] {
        if let Some(v) = master.get(k) {
            msub.insert(k.to_string(), v.clone());
        }
    }
    Ok(json!({"schema": 1, "user": user, "storage": storage, "master": msub}))
}

fn set_stat(s: &mut Value, key: &str, value: &str) {
    if let Some(obj) = s["storage"]["playerstats"]
        .as_object_mut()
        .and_then(|m| m.get_mut(key))
    {
        if let Some(o) = obj.as_object_mut() {
            o.insert("value".to_string(), Value::String(json!({"value": value}).to_string()));
        }
    }
}

fn stat_str(s: &Value, key: &str) -> String {
    s["storage"]["playerstats"]
        .get(key)
        .and_then(|o| o["value"].as_str())
        .and_then(|v| serde_json::from_str::<Value>(v).ok())
        .and_then(|v| v["value"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "0".to_string())
}

fn summary(s: &Value) -> (i64, i64, usize) {
    let cash = stat_str(s, "cash").parse().unwrap_or(0);
    let xp = stat_str(s, "xp").parse().unwrap_or(0);
    let items = s["storage"]["inventory"].as_object().map(|m| m.len()).unwrap_or(0);
    (cash, xp, items)
}

// The account as a new player has it: no levels, no stats, no campaign progress, an almost empty
// stash. The game itself gives the new-player kit and 65,000 credits on first login, so the seed
// carries none of it (issue #56).
fn fresh_state(root: &Path, name: &str) -> R<Value> {
    let mut s = new_state(root)?;
    s["user"]["display_name"] = json!(name);
    if let Some(m) = s["user"]["metadata"].as_object_mut() {
        for v in m.values_mut() {
            if v.is_number() {
                *v = json!(0);
            }
        }
    }
    s["leaderboards"] = json!({});
    let mut sets: Vec<(String, String)> = Vec::new();
    for (k, v) in [
        ("cash", START_CASH.to_string()),
        ("xp", "0".to_string()),
        ("points", "0".to_string()),
        ("chapterprogressions", "A-0-0".to_string()),
        ("factions", "0-0-0-0-0".to_string()),
    ] {
        if s["storage"]["playerstats"].get(k).is_some() {
            sets.push((k.to_string(), v));
        }
    }
    for k in ["skillsunlocked", "cosmeticsunlocked"] {
        if s["storage"]["playerstats"].get(k).is_some() {
            sets.push((k.to_string(), String::new()));
        }
    }
    if s["storage"]["playerstats"].get("contractstarttime").is_some() {
        sets.push(("contractstarttime".to_string(), contract_time(now() - CONTRACT_DUE as f64)));
    }
    for (k, v) in sets {
        set_stat(&mut s, &k, &v);
    }
    let keep = |o: &Value| {
        let text = o["value"].as_str().unwrap_or("");
        ["-Body01-", "-Head01-", "-Twitchvoicepack01-"].iter().any(|m| text.contains(m))
    };
    if let Some(inv) = s["storage"]["inventory"].as_object() {
        let kept: Map<String, Value> = inv
            .iter()
            .filter(|(_, o)| keep(o))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        s["storage"]["inventory"] = json!(kept);
    }
    if s["storage"].get("inventory").is_none() {
        s["storage"]["inventory"] = json!({});
    }
    s["storage"]["gifts"] = json!({});
    Ok(s)
}

// Marks the account as one the game has already set up, so its first login doesn't add the
// new-player kit on top of a packed stash.
fn set_up_already(s: &mut Value) {
    let template = s["storage"]["playerstats"]
        .as_object()
        .and_then(|m| m.values().next())
        .cloned()
        .unwrap_or(json!({}));
    s["storage"]
        .as_object_mut()
        .expect("state has storage")
        .entry("social".to_string())
        .or_insert_with(|| json!({}));
    for (k, v) in [
        ("created", contract_time(now())),
        ("accouttype", "TEST".to_string()),
    ] {
        let mut t = template.clone();
        if let Some(tobj) = t.as_object_mut() {
            tobj.insert(
                "value".to_string(),
                Value::String(json!({"value": v}).to_string()),
            );
        }
        s["storage"]["social"]
            .as_object_mut()
            .expect("social is an object")
            .insert(k.to_string(), t);
    }
}

// The best of everything that fits: top guns with ammo, full armour, the big bag, medicine in the gaps.
fn stacked(s: &mut Value, items: &BTreeMap<String, Item>, rows: i32) -> R<()> {
    let mut grid = Grid::from_state(s, items, rows);
    let armour = [
        "FullPanzerChest",
        "HeavyStahlhelmHelmet",
        "CustomPSHHelmet",
        "FreebooterBag",
        "FullPanzerRig",
        "BarrelBag",
    ];
    let guns = [
        "MG42Rifle",
        "FALRifle",
        "BrenMk2Rifle",
        "STG44Rifle",
        "HeavyThompsonSMG",
        "PPSHSmg",
        "SVURifle",
        "M1911GPistol",
        "1911GPistol",
    ];
    for row in armour.iter().chain(guns.iter()) {
        if items.contains_key(*row) {
            put_item(s, &mut grid, items, row, None);
        }
    }
    for row in [
        "762Ammo",
        "556Ammo",
        "10mmAmmo",
        "45Ammo",
        "9mmAmmo",
        "300Ammo",
        "12GaugeAmmo",
    ] {
        for _ in 0..3 {
            if items.contains_key(row) {
                put_item(s, &mut grid, items, row, None);
            }
        }
    }
    for row in [
        "LargeFirstAid",
        "SmallFirstAid",
        "Morphine",
        "BandageAid",
        "PirateFirstAid",
        "Ration",
        "WaterBottle",
    ] {
        for _ in 0..3 {
            if items.contains_key(row) {
                put_item(s, &mut grid, items, row, None);
            }
        }
    }
    let key = item_key(s);
    let uid = s["user"]["id"].as_str().unwrap_or("").to_string();
    let text = format!("{key}-StrikeFrigate_Ship-1-Vanquisher-0!0!0!0!0");
    s["storage"]["inventory"]
        .as_object_mut()
        .expect("state has inventory")
        .insert(key.clone(), inv_entry(&key, &text, true, &uid));
    Ok(())
}

// ---- save slots -------------------------------------------------------------------------------

const RESERVED: [&str; 24] = [
    "con", "prn", "aux", "nul", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

fn saves_dir(root: &Path) -> PathBuf {
    root.join("backend/saves")
}

fn slug(root: &Path, name: &str) -> String {
    // Runs of non-alphanumerics collapse to one dash, like the Python original's re.sub.
    let mut base = String::new();
    let mut last_dash = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            base.push('-');
            last_dash = true;
        }
    }
    while base.ends_with('-') {
        base.pop();
    }
    if base.is_empty() {
        base = "save".to_string();
    }
    if RESERVED.contains(&base.as_str()) {
        base += "-save";
    }
    let mut sid = base.clone();
    let mut n = 1;
    while saves_dir(root).join(&sid).exists() {
        n += 1;
        sid = format!("{base}-{n}");
    }
    sid
}

fn meta_path(root: &Path, sid: &str) -> PathBuf {
    saves_dir(root).join(sid).join("meta.json")
}

fn read_meta(root: &Path, sid: &str) -> R<Value> {
    read_json(&meta_path(root, sid))
}

fn write_meta(root: &Path, sid: &str, meta: &Value) -> R<()> {
    write_json(&meta_path(root, sid), meta)
}

pub fn authority(root: &Path) -> String {
    std::fs::read_to_string(root.join("config/save_authority.txt"))
        .map(|t| t.trim().to_string())
        .unwrap_or_else(|_| "local".to_string())
}

fn remote_base(root: &Path) -> Option<String> {
    let host = std::fs::read_to_string(root.join("bridge/backend.txt")).ok()?;
    let mut host = host.trim().to_string();
    if host.is_empty() {
        return None;
    }
    if !host.contains("://") {
        host = format!("http://{host}");
    }
    while host.ends_with('/') {
        host.pop();
    }
    Some(host)
}

fn remote_note(root: &Path, msg: &str) {
    let _ = std::fs::write(root.join("backend/last_remote_error.txt"), format!("{msg}\n"));
}

// Minimal HTTP/1.1 over TcpStream: the saves API is plain http on the LAN, so no client dep.
fn http_call(base: &str, method: &str, path: &str, body: Option<&[u8]>) -> R<Vec<u8>> {
    let rest = base.strip_prefix("http://").unwrap_or(base);
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(80)),
        None => (rest.to_string(), 80),
    };
    let mut stream = TcpStream::connect((host.as_str(), port)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .ok();
    let n = body.map(|b| b.len()).unwrap_or(0);
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {rest}\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|_| match body {
            Some(b) => stream.write_all(b),
            None => Ok(()),
        })
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("no header end in server reply")?;
    let status_ok = buf.starts_with(b"HTTP/1.0 2") || buf.starts_with(b"HTTP/1.1 2") || buf.starts_with(b"HTTP/1.1 200");
    if !status_ok {
        return Err(format!("server replied {}", String::from_utf8_lossy(&buf[..40.min(buf.len())])));
    }
    Ok(buf[split + 4..].to_vec())
}

fn active(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join("backend/active_save.txt"))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn size_for(needed: i32) -> i32 {
    STASH_H.max(STASH_MIN).min(needed).max(STASH_MIN)
}

fn rows_in_use(s: &Value, items: &BTreeMap<String, Item>) -> i32 {
    let grid = Grid::from_state(s, items, STASH_MAX);
    grid.used.iter().map(|(_, line)| line).max().map(|l| l + 1).unwrap_or(0)
}

pub fn stash_rows(meta: &Value) -> i32 {
    let rows = meta["stash_rows"]
        .as_i64()
        .map(|r| r as i32)
        .unwrap_or_else(|| {
            if meta["double_stash"].as_bool().unwrap_or(false) {
                STASH_H * 2
            } else {
                STASH_H
            }
        });
    rows.min(STASH_MAX)
}

/// Puts a finished game back in its slot. Safe to call any time the game isn't running.
pub fn settle(root: &Path) -> R<()> {
    let sid = match active(root) {
        Some(sid) => sid,
        None => return Ok(()),
    };
    let folder = saves_dir(root).join(&sid);
    let live = root.join("backend/state.json");
    if folder.is_dir() && live.exists() {
        copy_atomic(&live, &folder.join("state.json"))?;
        let crew = root.join("backend/crew.lua");
        if crew.exists() {
            copy_atomic(&crew, &folder.join("crew.lua"))?;
        }
        let raid_copy = root.join("backend/state.before-last-raid.json");
        if raid_copy.exists() {
            copy_atomic(&raid_copy, &folder.join("before-last-raid.json"))?;
            let _ = std::fs::remove_file(&raid_copy);
            let undo_crew = folder.join("before-last-raid-crew.lua");
            let crew_raid = root.join("backend/crew.before-last-raid.lua");
            if crew_raid.exists() {
                copy_atomic(&crew_raid, &undo_crew)?;
            } else if undo_crew.exists() {
                let _ = std::fs::remove_file(&undo_crew);
            }
        }
        let crew_raid = root.join("backend/crew.before-last-raid.lua");
        if crew_raid.exists() {
            let _ = std::fs::remove_file(&crew_raid);
        }
        if let Ok(meta) = read_meta(root, &sid) {
            let mut meta = meta;
            if let Some(m) = meta.as_object_mut() {
                m.insert("played".to_string(), json!(now()));
            }
            let _ = write_meta(root, &sid, &meta);
        }
    }
    if authority(root) == "remote" && live.exists() {
        if let (Some(base), Ok(bytes)) = (remote_base(root), std::fs::read(&live)) {
            if let Err(e) = http_call(&base, "POST", &format!("/saves/{sid}/state"), Some(&bytes)) {
                remote_note(root, &format!("settle {sid}: upload failed, the host keeps its last copy: {e}"));
            }
        }
    }
    let _ = std::fs::remove_file(root.join("backend/active_save.txt"));
    Ok(())
}

/// Makes `sid` the save PLAY uses: settles the old one, puts this save's state in play, and
/// records the stash height the mod reads in the menu.
pub fn activate(root: &Path, sid: &str) -> R<()> {
    settle(root)?;
    let mut remote = authority(root) == "remote";
    if remote {
        let fetched = match remote_base(root) {
            Some(base) => http_call(&base, "GET", &format!("/saves/{sid}/state"), None),
            None => Err("no server address in bridge/backend.txt".to_string()),
        };
        match fetched {
            Ok(data) => {
                let live = root.join("backend/state.json");
                let tmp = live.with_extension("tmp");
                if std::fs::write(&tmp, &data).is_err() || std::fs::rename(&tmp, &live).is_err() {
                    remote = false;
                }
            }
            Err(e) => {
                remote_note(root, &format!("activate {sid}: fetch failed, playing the local copy: {e}"));
                remote = false;
            }
        }
    }
    if !remote {
        copy_atomic(
            &saves_dir(root).join(sid).join("state.json"),
            &root.join("backend/state.json"),
        )?;
    }
    let slot_crew = saves_dir(root).join(sid).join("crew.lua");
    if slot_crew.exists() {
        copy_atomic(&slot_crew, &root.join("backend/crew.lua"))?;
    }
    let _ = std::fs::remove_file(root.join("backend/crew.before-last-raid.lua"));
    let rows = if meta_path(root, sid).exists() {
        stash_rows(&read_meta(root, sid).unwrap_or(json!({})))
    } else {
        STASH_H
    };
    let rows_file = root.join("config/stash_rows.txt");
    if rows != STASH_H {
        let _ = std::fs::write(&rows_file, format!("{rows}\n"));
    } else if rows_file.exists() {
        let _ = std::fs::remove_file(&rows_file);
    }
    let _ = std::fs::remove_file(root.join("backend/state.before-last-raid.json"));
    std::fs::write(root.join("backend/active_save.txt"), format!("{sid}\n")).map_err(|e| e.to_string())?;
    Ok(())
}

fn rebuild_meta(root: &Path, sid: &str) -> Value {
    let folder = saves_dir(root).join(sid);
    let when = std::fs::metadata(folder.join("state.json"))
        .and_then(|m| m.modified())
        .map(|t| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0))
        .unwrap_or(0.0);
    let mut meta = json!({"name": sid.replace('-', " "), "cheat": false, "created": when, "played": when});
    if let (Ok(state), Ok(items)) = (read_json(&folder.join("state.json")), load_items(root)) {
        if let Some(m) = meta.as_object_mut() {
            m.insert("stash_rows".to_string(), json!(size_for(rows_in_use(&state, &items))));
        }
    }
    let _ = write_meta(root, sid, &meta);
    meta
}

fn repair_rows(root: &Path, sid: &str, meta: &Value) -> Value {
    match (read_json(&saves_dir(root).join(sid).join("state.json")), load_items(root)) {
        (Ok(state), Ok(items)) => {
            let mut m = meta.as_object().cloned().unwrap_or_default();
            m.insert("stash_rows".to_string(), json!(size_for(rows_in_use(&state, &items))));
            let m = json!(m);
            let _ = write_meta(root, sid, &m);
            m
        }
        _ => meta.clone(),
    }
}

/// Every save, newest first. One whose files can't be read is listed as damaged.
pub fn listing(root: &Path) -> R<Vec<SaveInfo>> {
    let mut out = Vec::new();
    let dir = saves_dir(root);
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut sids: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    sids.sort();
    for sid in sids {
        let folder = dir.join(&sid);
        let meta = read_meta(root, &sid).unwrap_or(json!({}));
        let (cash, xp, items, damaged) = match read_json(&folder.join("state.json")) {
            Ok(state) => {
                let (c, x, n) = summary(&state);
                (c, x, n, false)
            }
            Err(_) => (0, 0, 0, true),
        };
        let mut meta = if !damaged && meta.as_object().map(|m| m.is_empty()).unwrap_or(true) {
            rebuild_meta(root, &sid)
        } else {
            meta
        };
        if !damaged && !meta["stash_rows"].is_number() && !meta["double_stash"].as_bool().unwrap_or(false) {
            meta = repair_rows(root, &sid, &meta);
        }
        let rows = stash_rows(&meta);
        let can_undo = folder.join("before-last-raid.json").exists();
        let name = meta["name"].as_str().unwrap_or(&sid).to_string();
        let played = meta["played"].as_f64().unwrap_or_else(|| {
            std::fs::metadata(&folder)
                .and_then(|m| m.modified())
                .map(|t| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0))
                .unwrap_or(0.0)
        });
        out.push(SaveInfo {
            id: sid,
            name,
            cash,
            xp,
            items,
            played,
            stash_rows: if damaged { STASH_H } else { rows },
            can_undo,
            damaged,
        });
    }
    out.sort_by(|a, b| b.played.total_cmp(&a.played));
    Ok(out)
}

pub fn create(root: &Path, name: &str, gear: bool, money: bool, rows: i32) -> R<String> {
    if !(STASH_MIN..=STASH_MAX).contains(&rows) {
        return Err(format!("stash rows must be {STASH_MIN}-{STASH_MAX}"));
    }
    let items = load_items(root)?;
    let mut s = fresh_state(root, name)?;
    if gear {
        stacked(&mut s, &items, rows)?;
        set_up_already(&mut s);
        set_stat(&mut s, "cash", &NEW_PLAYER_CASH.to_string());
    }
    if money {
        s["cheat"] = json!(true);
        set_stat(&mut s, "cash", &CHEAT_CASH.to_string());
    }
    let sid = slug(root, name);
    let folder = saves_dir(root).join(&sid);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    write_json(&folder.join("state.json"), &s)?;
    write_meta(
        root,
        &sid,
        &json!({"name": name, "cheat": money, "gear": gear, "stash_rows": rows, "created": now(), "played": now()}),
    )?;
    Ok(sid)
}

pub fn rename(root: &Path, sid: &str, name: &str) -> R<()> {
    let mut meta = read_meta(root, sid)?;
    if let Some(m) = meta.as_object_mut() {
        m.insert("name".to_string(), json!(name));
    }
    write_meta(root, sid, &meta)
}

fn copy_tree(src: &Path, dst: &Path) -> R<()> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let to = dst.join(e.file_name());
        if e.path().is_dir() {
            copy_tree(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn copy(root: &Path, sid: &str) -> R<String> {
    let meta = read_meta(root, sid)?;
    let name = meta["name"].as_str().unwrap_or(sid).to_string();
    let new = slug(root, &format!("{name} copy"));
    copy_tree(&saves_dir(root).join(sid), &saves_dir(root).join(&new))?;
    let mut meta = meta;
    if let Some(m) = meta.as_object_mut() {
        m.insert("name".to_string(), json!(format!("{name} copy")));
        m.insert("played".to_string(), json!(now()));
    }
    write_meta(root, &new, &meta)?;
    Ok(new)
}

pub fn delete(root: &Path, sid: &str) -> R<()> {
    std::fs::remove_dir_all(saves_dir(root).join(sid)).map_err(|e| e.to_string())
}

pub fn stamp_public() -> String {
    let (y, m, d, h, mi, _) = split_time(now());
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}")
}

/// A backup of a save: one zip (its meta.json, state.json and crew.lua), on the Desktop unless
/// out_dir is given.
pub fn export(root: &Path, sid: &str, out_dir: Option<&Path>) -> R<PathBuf> {
    let mut out = out_dir.map(|p| p.to_path_buf()).unwrap_or_else(|| home().join("Desktop"));
    if !out.is_dir() {
        out = home();
    }
    let path = out.join(format!("MaraudersOffline-save-{sid}-{ts}.zip", ts = stamp_public()));
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut w = zip::ZipWriter::new(file);
    for f in ["meta.json", "state.json", "crew.lua"] {
        let src = saves_dir(root).join(sid).join(f);
        if src.exists() {
            let data = std::fs::read(&src).map_err(|e| e.to_string())?;
            w.start_file(f, zip::write::FileOptions::<()>::default())
                .map_err(|e| e.to_string())?;
            w.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    w.finish().map_err(|e| e.to_string())?;
    Ok(path)
}

fn is_zip(path: &Path) -> bool {
    match std::fs::File::open(path) {
        Ok(mut f) => {
            let mut magic = [0u8; 4];
            matches!(f.read_exact(&mut magic), Ok(_)) && &magic[..2] == b"PK"
        }
        Err(_) => false,
    }
}

fn adopt(root: &Path, meta: &Value, state: &Value) -> R<String> {
    if !state.is_object() || !state["storage"].is_object() || !meta.is_object() {
        return Err("not a Marauders Offline save".to_string());
    }
    let mut name = meta["name"].as_str().unwrap_or("Imported save").to_string();
    let taken: Vec<String> = match std::fs::read_dir(saves_dir(root)) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter_map(|p| read_meta(root, &p.file_name().unwrap().to_string_lossy()).ok())
            .filter_map(|m| m["name"].as_str().map(|s| s.to_string()))
            .collect(),
        Err(_) => Vec::new(),
    };
    if taken.contains(&name) {
        name += " (imported)";
    }
    let sid = slug(root, &name);
    std::fs::create_dir_all(saves_dir(root).join(&sid)).map_err(|e| e.to_string())?;
    let mut meta = meta.clone();
    if let Some(m) = meta.as_object_mut() {
        m.insert("name".to_string(), json!(name.clone()));
    }
    write_json(&saves_dir(root).join(&sid).join("state.json"), state)?;
    write_meta(root, &sid, &meta)?;
    Ok(name)
}

/// Saves from a backup zip, a save folder, or an older install's folder. Nothing at the source
/// is changed. Returns the names of the saves added.
pub fn import_from(root: &Path, path: &Path) -> R<Vec<String>> {
    std::fs::create_dir_all(saves_dir(root)).map_err(|e| e.to_string())?;
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let own = std::fs::canonicalize(saves_dir(root)).unwrap_or_else(|_| saves_dir(root));
    if abs.starts_with(&own) {
        return Err("that's this install's own saves folder".to_string());
    }
    if path.is_file() && is_zip(path) {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        let meta: Value = {
            let mut f = z.by_name("meta.json").map_err(|e| e.to_string())?;
            let mut s = String::new();
            f.read_to_string(&mut s).map_err(|e| e.to_string())?;
            serde_json::from_str(&s).map_err(|e| e.to_string())?
        };
        let state: Value = {
            let mut f = z.by_name("state.json").map_err(|e| e.to_string())?;
            let mut s = String::new();
            f.read_to_string(&mut s).map_err(|e| e.to_string())?;
            serde_json::from_str(&s).map_err(|e| e.to_string())?
        };
        return Ok(vec![adopt(root, &meta, &state)?]);
    }
    let mut folders = Vec::new();
    if path.join("state.json").is_file() && path.join("meta.json").is_file() {
        folders.push(path.to_path_buf());
    } else {
        let root_c = [
            path.join("backend/saves"),
            path.join("saves"),
            path.to_path_buf(),
        ]
        .into_iter()
        .find(|c| c.is_dir());
        if let Some(root_c) = root_c {
            let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root_c)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.join("state.json").is_file() && p.join("meta.json").is_file())
                .collect();
            dirs.sort();
            folders = dirs;
        }
    }
    let mut names = Vec::new();
    for f in folders {
        let meta = read_json(&f.join("meta.json"))?;
        let state = read_json(&f.join("state.json"))?;
        names.push(adopt(root, &meta, &state)?);
    }
    Ok(names)
}

/// Back to the moment the last raid started: for a raid that ended without an extraction you wanted.
pub fn undo_last_raid(root: &Path, sid: &str) -> R<()> {
    let folder = saves_dir(root).join(sid);
    let state = folder.join("state.json");
    if state.exists() {
        let readable = read_json(&state)
            .map(|s| s["storage"].is_object())
            .unwrap_or(false);
        if !readable {
            let _ = copy_atomic(&state, &folder.join("state.damaged.json"));
        }
    }
    copy_atomic(&folder.join("before-last-raid.json"), &state)?;
    let _ = std::fs::remove_file(folder.join("before-last-raid.json"));
    let undo_crew = folder.join("before-last-raid-crew.lua");
    if undo_crew.exists() {
        copy_atomic(&undo_crew, &folder.join("crew.lua"))?;
        let _ = std::fs::remove_file(undo_crew);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("pve-gui-saves-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("backend/saves")).unwrap();
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap()
            .to_path_buf();
        std::fs::create_dir_all(root.join("assets/saves")).unwrap();
        std::fs::copy(repo.join("assets/saves/items.json"), root.join("assets/saves/items.json")).unwrap();
        std::fs::copy(repo.join("backend/seed.json"), root.join("backend/seed.json")).unwrap();
        root
    }

    #[test]
    fn create_list_rename_copy_delete() {
        let root = temp_root("basic");
        let sid = create(&root, "Weekend raider", false, false, 15).unwrap();
        let list = listing(&root).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Weekend raider");
        assert_eq!(list[0].cash, START_CASH);
        assert_eq!(list[0].stash_rows, 15);

        let gear = create(&root, "Geared", true, false, 20).unwrap();
        let list = listing(&root).unwrap();
        let g = list.iter().find(|s| s.id == gear).unwrap();
        assert_eq!(g.cash, NEW_PLAYER_CASH);
        assert!(g.items > 5, "gear save should have a packed stash");

        rename(&root, &sid, "Renamed").unwrap();
        let list = listing(&root).unwrap();
        assert!(list.iter().any(|s| s.id == sid && s.name == "Renamed"));

        let dup = copy(&root, &sid).unwrap();
        assert!(dup != sid);
        let list = listing(&root).unwrap();
        assert_eq!(list.len(), 3);

        delete(&root, &dup).unwrap();
        assert_eq!(listing(&root).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_import_round_trip() {
        let root = temp_root("zip");
        create(&root, "Backup me", false, false, 12).unwrap();
        let out = std::env::temp_dir().join(format!("pve-gui-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let path = export(&root, "backup-me", Some(&out)).unwrap();
        assert!(path.exists());

        let other = temp_root("zip2");
        let names = import_from(&other, &path).unwrap();
        assert_eq!(names.len(), 1);
        let list = listing(&other).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].stash_rows, 12);

        // importing the same zip again gets " (imported)"
        let names = import_from(&other, &path).unwrap();
        assert!(names[0].contains("(imported)"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn slug_and_rows() {
        let root = temp_root("slug");
        assert_eq!(slug(&root, "Nul"), "nul-save");
        assert_eq!(slug(&root, "  Hello  World  "), "hello-world");
        assert_eq!(slug(&root, "  "), "save");
        let sid = create(&root, "Same", false, false, 10).unwrap();
        assert_eq!(sid, "same");
        let sid2 = create(&root, "Same", false, false, 10).unwrap();
        assert_eq!(sid2, "same-2");
        // old double-stash saves (30 rows) are capped at the byte-index ceiling
        assert_eq!(stash_rows(&json!({"double_stash": true})), STASH_MAX);
        assert_eq!(stash_rows(&json!({"stash_rows": 99})), STASH_MAX);
        let _ = std::fs::remove_dir_all(&root);
    }
}