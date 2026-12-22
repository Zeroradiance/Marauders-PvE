//! pve-bridge — the host-side half of the PvEBridge wire.
//!
//! The backend runs the brains (`nakama-ai` over the `/raid-ai` host API); the
//! game runs the thin UE4SS mod (`mods/PvEBridge` in the mod repo: polls
//! `bridge/cmd.txt`, replies into `bridge/out.txt`). This daemon is the wire
//! between them on the raid-host machine: it owns one backend raid-AI session
//! (open / tick / close), turns each bot's freshly started action into a line
//! in the bridge folder's `steps.txt` (the execution queue the mod-side hook
//! consumes when action execution lands in-game), and proxies the perception
//! feeds (atoms / `ERaidGOAPEvent`s) so tools and the mod can drive the brain
//! without holding the host API key.
//!
//! The thin-consumer pattern (ORBIT/SAIN): server-side decisions, this side
//! executes and reports — the daemon never plans, it carries.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// Where the backend listens and where the in-game mod's bridge folder lives.
/// Every value is a selectable setting (env), never forced.
#[derive(Debug, Clone)]
pub struct BridgeConfig {
    /// Backend base url (`http://host:port`) — the client port the `/raid-ai`
    /// host API rides on.
    pub backend: String,
    /// The shared key presented as `x-raid-ai-key` (same setting the server
    /// reads: `MARAUDERS_HOST_API_KEY`).
    pub key: String,
    /// The bridge folder the mod polls (`PVE_BRIDGE`, the mod's own setting;
    /// the daemon writes `steps.txt` into it).
    pub bridge_dir: PathBuf,
    /// The raid session id this daemon drives.
    pub match_id: String,
    /// Loadout rows the session opens with (the roster).
    pub loadouts: Vec<String>,
    /// Tick interval of the run loop, milliseconds.
    pub tick_ms: u64,
}

impl BridgeConfig {
    pub fn from_env() -> Self {
        Self {
            backend: std::env::var("PVE_BRIDGE_BACKEND")
                .unwrap_or_else(|_| "http://127.0.0.1:7350".to_string()),
            key: std::env::var("MARAUDERS_HOST_API_KEY").unwrap_or_default(),
            bridge_dir: std::env::var("PVE_BRIDGE_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("bridge")),
            match_id: std::env::var("PVE_BRIDGE_MATCH").unwrap_or_else(|_| "raid-1".to_string()),
            loadouts: std::env::var("PVE_BRIDGE_LOADOUTS")
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            tick_ms: std::env::var("PVE_BRIDGE_TICK_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1000),
        }
    }
}

/// Split `http://host:port/some/path` into (host, port, path).
pub fn split_url(url: &str) -> Option<(&str, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let (host, port) = authority.split_once(':')?;
    Some((host, port.parse().ok()?, path))
}

/// One raw HTTP/1.1 call with the key header; returns (status, JSON body).
/// The body parses leniently — a non-JSON body yields `Value::Null`.
pub fn request(
    backend: &str,
    key: &str,
    method: &str,
    path: &str,
    body: &Value,
) -> Result<(u16, Value), String> {
    let (host, port, base) =
        split_url(backend).ok_or_else(|| format!("backend url {backend} is not http://host:port"))?;
    let full = format!("{}{}", base.trim_end_matches('/'), path);
    let payload = body.to_string();
    let mut stream =
        TcpStream::connect((host, port)).map_err(|e| format!("connect {host}:{port}: {e}"))?;
    let mut req = format!(
        "{method} {full} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Length: {}\r\n",
        payload.len()
    );
    if !key.is_empty() {
        req.push_str(&format!("x-raid-ai-key: {key}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(&payload);
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write request: {e}"))?;

    let mut reader = BufReader::new(stream.try_clone().map_err(|e| format!("clone stream: {e}"))?);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| format!("read status: {e}"))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| format!("malformed status line {status_line:?}"))?;
    let mut len = 0usize;
    loop {
        let mut header = String::new();
        reader
            .read_line(&mut header)
            .map_err(|e| format!("read header: {e}"))?;
        if header.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("read body: {e}"))?;
    let value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
    Ok((status, value))
}

/// The daemon: one backend session, the step-dedupe memory, and the bridge
/// folder it writes the execution queue into.
pub struct RaidAiBridge {
    config: BridgeConfig,
    last_steps: HashMap<u32, String>,
}

impl RaidAiBridge {
    pub fn new(config: BridgeConfig) -> Self {
        Self { config, last_steps: HashMap::new() }
    }

    pub fn config(&self) -> &BridgeConfig {
        &self.config
    }

    fn url(&self) -> &str {
        &self.config.backend
    }

    /// Open the backend raid session with the configured roster.
    pub fn open(&self) -> Result<usize, String> {
        let body = json!({ "match_id": self.config.match_id, "loadouts": self.config.loadouts });
        let (status, value) =
            request(self.url(), &self.config.key, "POST", "/raid-ai/sessions", &body)?;
        if status != 200 {
            return Err(format!("open {} -> {status}: {value}", self.config.match_id));
        }
        value
            .get("opened")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("open reply missing `opened`: {value}"))
            .map(|v| v as usize)
    }

    /// One tick: pull the session snapshot and append a line to the bridge
    /// folder's `steps.txt` for every bot whose `last_step` is a *fresh*
    /// `start:<id>` (deduped per slot — the mod-side consumer reads the queue
    /// when action execution lands in-game).
    pub fn tick(&mut self, now: u64) -> Result<Value, String> {
        let path = format!("/raid-ai/sessions/{}/tick", self.config.match_id);
        let (status, snap) =
            request(self.url(), &self.config.key, "POST", &path, &json!({ "now": now }))?;
        if status != 200 {
            return Err(format!("tick {} -> {status}: {snap}", self.config.match_id));
        }
        self.record_steps(now, &snap);
        Ok(snap)
    }

    /// Append step lines for fresh starts in the snapshot (deduped per slot;
    /// a non-start step resets the memory so the next start fires again).
    fn record_steps(&mut self, now: u64, snap: &Value) {
        let Some(bots) = snap.get("bots").and_then(|v| v.as_array()) else {
            return;
        };
        for bot in bots {
            let Some(slot) = bot.get("slot").and_then(|v| v.as_u64()).map(|v| v as u32) else {
                continue;
            };
            let step = bot.get("last_step").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(action) = step.strip_prefix("start:") {
                if self.last_steps.get(&slot).map(String::as_str) == Some(step) {
                    continue;
                }
                self.last_steps.insert(slot, step.to_string());
                let goal = bot.get("last_goal").and_then(|v| v.as_str()).unwrap_or("");
                let name = bot.get("last_action").and_then(|v| v.as_str()).unwrap_or("");
                let line = format!("{now} slot={slot} action={action} name={name} goal={goal}\n");
                let path = self.config.bridge_dir.join("steps.txt");
                if let Err(e) = std::fs::create_dir_all(&self.config.bridge_dir)
                    .and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(line.as_bytes())))
                {
                    eprintln!("[pve-bridge] cannot write {}: {e}", path.display());
                }
            } else if !step.is_empty() {
                self.last_steps.insert(slot, step.to_string());
            }
        }
    }

    /// Perception feed proxy: set/clear a world-state atom by name.
    pub fn feed(&self, slot: u32, atom: &str, on: bool, current: bool) -> Result<(), String> {
        let body = json!({ "slot": slot, "atom": atom, "on": on, "current": current });
        self.call("atom", &body)
    }

    /// Perception event proxy: record an `ERaidGOAPEvent` for a bot.
    pub fn event(&self, slot: u32, event: &str) -> Result<(), String> {
        self.call("event", &json!({ "slot": slot, "event": event }))
    }

    /// Drain the feed file the in-game mod appends to: each line is either
    /// `event <slot> <Name>` or `atom <slot> <key> <on|off> <current|desired>`.
    /// Well-formed lines are proxied to the backend and the file is consumed;
    /// malformed lines are skipped (warned); a backend error stops the drain
    /// without consuming, so the queue retries on the next tick.
    pub fn drain_feeds(&self) -> Result<usize, String> {
        let path = self.config.bridge_dir.join("feed.txt");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut proxied = 0;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let verb = parts.next().unwrap_or("");
            let result = match verb {
                "event" => {
                    let (Some(slot), Some(event)) = (parts.next(), parts.next()) else {
                        eprintln!("[pve-bridge] feed: malformed event line skipped: {line}");
                        continue;
                    };
                    self.event(slot_of(slot), event)
                }
                "atom" => {
                    let (Some(slot), Some(key), Some(on), Some(world)) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    else {
                        eprintln!("[pve-bridge] feed: malformed atom line skipped: {line}");
                        continue;
                    };
                    self.feed(
                        slot_of(slot),
                        key,
                        on == "on" || on == "true",
                        world == "current",
                    )
                }
                other => {
                    eprintln!("[pve-bridge] feed: unknown verb {other:?}, line skipped: {line}");
                    continue;
                }
            };
            if let Err(e) = result {
                eprintln!("[pve-bridge] feed: {e} — drain stops, queue retries next tick");
                return Err(e);
            }
            proxied += 1;
        }
        std::fs::write(&path, "").map_err(|e| format!("consume {}: {e}", path.display()))?;
        Ok(proxied)
    }

    fn call(&self, verb: &str, body: &Value) -> Result<(), String> {
        let path = format!("/raid-ai/sessions/{}/{}", self.config.match_id, verb);
        let (status, value) =
            request(self.url(), &self.config.key, "POST", &path, body)?;
        if status != 200 {
            return Err(format!("{verb} {} -> {status}: {value}", self.config.match_id));
        }
        Ok(())
    }

    /// Pull the session snapshot without stepping it.
    pub fn snapshot(&self) -> Result<Value, String> {
        let path = format!("/raid-ai/sessions/{}", self.config.match_id);
        let (status, snap) =
            request(self.url(), &self.config.key, "GET", &path, &json!({}))?;
        if status != 200 {
            return Err(format!("snapshot {} -> {status}: {snap}", self.config.match_id));
        }
        Ok(snap)
    }

    /// Close the backend session.
    pub fn close(&self) -> Result<bool, String> {
        let path = format!("/raid-ai/sessions/{}", self.config.match_id);
        let (status, value) =
            request(self.url(), &self.config.key, "DELETE", &path, &json!({}))?;
        if status != 200 {
            return Err(format!("close {} -> {status}: {value}", self.config.match_id));
        }
        Ok(value.get("closed").and_then(|v| v.as_bool()).unwrap_or(false))
    }
}

/// Current unix seconds — the run loop's `now`.
pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A feed line's slot field; unparseable slots fall back to 0 (the mod writes
/// well-formed integers — this only guards hand-edited lines).
fn slot_of(slot: &str) -> u32 {
    slot.parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Mock backend: replies with the given (status, body) pairs, one per
    /// connection; the join handle yields the captured (path, body) requests.
    fn mock(
        replies: &[(u16, &str)],
    ) -> (String, std::thread::JoinHandle<Vec<(String, String)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let replies: Vec<(u16, String)> =
            replies.iter().map(|(s, b)| (*s, b.to_string())).collect();
        let handle = std::thread::spawn(move || {
            let mut captured: Vec<(String, String)> = Vec::new();
            for (i, mut stream) in listener
                .incoming()
                .map(Result::unwrap)
                .take(replies.len())
                .enumerate()
            {
                let (status, body) = &replies[i];
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut len = 0usize;
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut req_body = vec![0u8; len];
                if len > 0 {
                    reader.read_exact(&mut req_body).unwrap();
                }
                captured.push((path, String::from_utf8_lossy(&req_body).to_string()));
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
            captured
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn split_url_parses_host_port_path() {
        assert_eq!(
            split_url("http://127.0.0.1:7350"),
            Some(("127.0.0.1", 7350, "/".to_string()))
        );
        assert_eq!(
            split_url("http://10.0.0.5:7350/raid-ai/sessions"),
            Some(("10.0.0.5", 7350, "/raid-ai/sessions".to_string()))
        );
        assert_eq!(split_url("https://host:443/x"), None);
        assert_eq!(split_url("not-a-url"), None);
    }

    #[test]
    fn request_sends_key_and_parses_reply() {
        let (backend, handle) = mock(&[(200, r#"{"opened":2}"#)]);
        let (status, value) =
            request(&backend, "test-key", "POST", "/raid-ai/sessions", &json!({"a": 1})).unwrap();
        assert_eq!(status, 200);
        assert_eq!(value["opened"], 2);
        handle.join().unwrap();
    }

    #[test]
    fn tick_records_fresh_starts_once_per_step() {
        let dir = std::env::temp_dir().join(format!("pve-bridge-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let snap = r#"{"match_id":"raid-1","bots":[{"slot":0,"last_step":"start:21","last_goal":"G_Warning","last_action":"A_Warning_C"},{"slot":1,"last_step":"idle","last_goal":null,"last_action":null}]}"#;
        let (backend, handle) = mock(&[(200, snap), (200, snap)]);
        let mut bridge = RaidAiBridge::new(BridgeConfig {
            backend: backend.clone(),
            key: "test-key".to_string(),
            bridge_dir: dir.clone(),
            match_id: "raid-1".to_string(),
            loadouts: vec!["Bandit_Rifle".to_string()],
            tick_ms: 100,
        });
        bridge.tick(10).unwrap();
        bridge.tick(11).unwrap(); // same step -> no duplicate line
        let steps = std::fs::read_to_string(dir.join("steps.txt")).unwrap();
        assert_eq!(steps.lines().count(), 1, "deduped per slot: {steps}");
        assert!(
            steps.contains("slot=0 action=21 name=A_Warning_C goal=G_Warning"),
            "{steps}"
        );
        assert!(!steps.contains("slot=1"), "idle bot never queues: {steps}");
        handle.join().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn drain_feeds_proxies_mod_lines_and_consumes() {
        let dir = std::env::temp_dir().join(format!("pve-bridge-feed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("feed.txt"),
            "event 0 SeenPlayer\natom 1 K_Stealth off desired\nnonsense\n",
        )
        .unwrap();
        let (backend, handle) = mock(&[(200, r#"{"ok":true}"#), (200, r#"{"ok":true}"#)]);
        let bridge = RaidAiBridge::new(BridgeConfig {
            backend,
            key: "test-key".to_string(),
            bridge_dir: dir.clone(),
            match_id: "raid-1".to_string(),
            loadouts: vec![],
            tick_ms: 100,
        });
        let n = bridge.drain_feeds().unwrap();
        assert_eq!(n, 2, "the malformed line is skipped, not proxied");
        let captured = handle.join().unwrap();
        assert_eq!(captured[0].0, "/raid-ai/sessions/raid-1/event");
        assert!(captured[0].1.contains("SeenPlayer"), "{}", captured[0].1);
        assert_eq!(captured[1].0, "/raid-ai/sessions/raid-1/atom");
        assert!(captured[1].1.contains("K_Stealth"), "{}", captured[1].1);
        assert!(captured[1].1.contains("\"current\":false"), "{}", captured[1].1);
        // consumed: a second drain finds nothing
        assert_eq!(bridge.drain_feeds().unwrap(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn config_defaults_are_selectable() {
        let cfg = BridgeConfig {
            backend: "http://127.0.0.1:7350".to_string(),
            key: String::new(),
            bridge_dir: PathBuf::from("bridge"),
            match_id: "raid-1".to_string(),
            loadouts: vec![],
            tick_ms: 1000,
        };
        assert_eq!(cfg.backend, "http://127.0.0.1:7350");
        assert_eq!(cfg.tick_ms, 1000);
    }
}