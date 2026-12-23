//! The saves API — fetch/upload surface for dedicated-mode save authority
//! (docs/SAVE-AUTHORITY.md). The dedicated host owns the save dir (the one copy
//! of truth): the launcher's Play path pulls a profile from here instead of
//! copying a local file, and settled profiles upload back.
//!
//! Layout mirrors the launcher's `backend/saves/`: `<saves_dir>/<id>/state.json`.
//! Enabled by `MARAUDERS_SAVES_DIR` (empty = disabled, 404). When enabled and
//! `MARAUDERS_HOST_API_KEY` is set, the same `x-raid-ai-key` header is required;
//! with no key the surface is open on the configured port (an explicit local/LAN
//! choice, same exposure class as the rest of the lite edition).
//!
//! `POST /saves/<id>/settle` is the dedicated-mode raid settlement (SAVE-AUTHORITY
//! step 2): the host books one closed raid's tally (raidsummary vocabulary:
//! outcome / kills / loot) into the authoritative `user.metadata`, accumulating
//! per stat the way `AuthService::apply_stat_deltas` does.

use std::net::TcpStream;

use serde_json::json;

use crate::http::{self, Request};
use crate::Server;

/// Save ids are launcher-generated (`save-1` & friends); anything outside
/// [A-Za-z0-9_-] is rejected so the id can never escape the saves dir.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Handle a request whose path starts with `/saves`; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/saves") {
        return false;
    }
    if server.config.saves_dir.is_empty() {
        http::respond(
            stream,
            404,
            r#"{"error":"saves api not configured (set MARAUDERS_SAVES_DIR)"}"#,
        );
        return true;
    }
    if !server.config.host_api_key.is_empty() {
        let key = http::header(&req.headers, "x-raid-ai-key").unwrap_or("");
        if key != server.config.host_api_key {
            http::respond(stream, 401, r#"{"error":"bad host api key"}"#);
            return true;
        }
    }
    let rest = req.path.strip_prefix("/saves").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    let (id, verb) = match segs.as_slice() {
        [id, "state"] | [id, "settle"] if valid_id(id) => (*id, segs[1]),
        _ => {
            http::respond(
                stream,
                400,
                r#"{"error":"expected /saves/<id>/state or /saves/<id>/settle"}"#,
            );
            return true;
        }
    };
    let path = std::path::Path::new(&server.config.saves_dir)
        .join(id)
        .join("state.json");
    match (req.method.as_str(), verb) {
        ("GET", "state") => match std::fs::read(&path) {
            Ok(bytes) => http::respond(
                stream,
                200,
                &String::from_utf8_lossy(&bytes),
            ),
            Err(_) => http::respond(stream, 404, &json!({"error": "no such save"}).to_string()),
        },
        ("POST", "state") => {
            if let Some(parent) = path.parent() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    http::respond(
                        stream,
                        500,
                        &json!({"error": format!("cannot create save dir: {e}")}).to_string(),
                    );
                    return true;
                }
            }
            match std::fs::write(&path, &req.body) {
                Ok(()) => http::respond(stream, 200, &json!({"result": 0}).to_string()),
                Err(e) => http::respond(
                    stream,
                    500,
                    &json!({"error": format!("cannot write save: {e}")}).to_string(),
                ),
            }
        }
        ("POST", "settle") => settle(stream, &path, &req.body),
        _ => http::respond(stream, 405, r#"{"error":"method not allowed"}"#),
    }
    true
}

/// Book one closed raid into the authoritative profile (dedicated-mode raid
/// settlement). Deltas accumulate per stat the way `apply_stat_deltas` does
/// (missing/non-numeric starts at zero); `Extracted` books the escape and the
/// loot cash, `Died` books the death and loses the loot. The merged file goes
/// down via tmp+rename so the authoritative copy never tears.
fn settle(stream: &mut TcpStream, path: &std::path::Path, body: &[u8]) {
    let state: serde_json::Value = match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(_) => {
                http::respond(stream, 400, r#"{"error":"state.json unreadable"}"#);
                return;
            }
        },
        Err(_) => {
            http::respond(stream, 404, &json!({"error": "no such save"}).to_string());
            return;
        }
    };
    let payload: serde_json::Value = serde_json::from_slice(body).unwrap_or(json!(null));
    let merged = match apply_settle(&state, &payload) {
        Ok(v) => v,
        Err(e) => {
            http::respond(stream, 400, &json!({"error": e}).to_string());
            return;
        }
    };
    let metadata = merged
        .get("user")
        .and_then(|u| u.get("metadata"))
        .cloned()
        .unwrap_or(json!({}));
    let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
    let text = merged.to_string();
    if std::fs::write(&tmp, &text).is_err()
        || std::fs::rename(&tmp, path).is_err()
    {
        http::respond(
            stream,
            500,
            r#"{"error":"cannot write settled save"}"#,
        );
        return;
    }
    http::respond(
        stream,
        200,
        &json!({"result": 0, "metadata": metadata}).to_string(),
    );
}

/// Pure tally application: the raidsummary vocabulary in, the settled state
/// out. Errors are wire messages.
fn apply_settle(state: &serde_json::Value, body: &serde_json::Value) -> Result<serde_json::Value, String> {
    let outcome = body.get("outcome").and_then(|v| v.as_str()).unwrap_or("");
    if !matches!(outcome, "Extracted" | "Died" | "Left") {
        return Err("outcome must be Extracted/Died/Left".into());
    }
    let mut root = state
        .as_object()
        .cloned()
        .ok_or_else(|| "state.json is not an object".to_string())?;
    let mut user = root
        .get("user")
        .and_then(|u| u.as_object().cloned())
        .ok_or_else(|| "state.json has no user".to_string())?;
    let mut meta = user
        .get("metadata")
        .and_then(|m| m.as_object().cloned())
        .unwrap_or_default();
    let mut bump = |stat: &str, by: i64| {
        let cur = meta.get(stat).and_then(|v| v.as_i64()).unwrap_or(0);
        meta.insert(stat.to_string(), json!(cur + by));
    };
    bump("Matches", 1);
    if outcome == "Extracted" {
        bump("Escapes", 1);
    }
    if outcome == "Died" {
        bump("Deaths", 1);
    }
    if let Some(kills) = body.get("kills").and_then(|v| v.as_object()) {
        for (stat, n) in kills {
            if stat.starts_with("K_") {
                if let Some(n) = n.as_i64() {
                    bump(stat, n);
                }
            }
        }
    }
    let loot_count = body.get("loot_count").and_then(|v| v.as_i64()).unwrap_or(0);
    let loot_worth = body.get("loot_worth").and_then(|v| v.as_i64()).unwrap_or(0);
    bump("Looted", loot_count);
    if outcome == "Extracted" {
        bump("TotalCash", loot_worth);
    }
    user.insert("metadata".into(), serde_json::Value::Object(meta));
    root.insert("user".into(), serde_json::Value::Object(user));
    Ok(serde_json::Value::Object(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http;
    use std::io::{BufRead, Read, Write};
    use std::sync::Arc;

    /// One raw HTTP/1.1 call; returns (status, body).
    fn call(port: u16, method: &str, path: &str, key: Option<&str>, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n",
            body.len()
        );
        if let Some(k) = key {
            req.push_str(&format!("x-raid-ai-key: {k}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        stream.write_all(req.as_bytes()).unwrap();
        let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        let code: u16 = status.split_whitespace().nth(1).unwrap().parse().unwrap();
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
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).unwrap();
        (code, String::from_utf8_lossy(&buf).to_string())
    }

    #[test]
    fn saves_dir_empty_disables_the_surface() {
        let cfg = Config::test();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();
        let (code, _) = call(port, "GET", "/saves/save-1/state", None, "");
        assert_eq!(code, 404);
    }

    #[test]
    fn fetch_upload_roundtrip_and_id_guard() {
        let saves = std::env::temp_dir().join(format!(
            "nakama-saves-http-{}-{}",
            std::process::id(),
            "rt"
        ));
        let mut cfg = Config::test();
        cfg.saves_dir = saves.to_string_lossy().to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();

        // unknown save 404s
        let (code, _) = call(port, "GET", "/saves/save-9/state", None, "");
        assert_eq!(code, 404);
        // upload creates the save
        let (code, body) = call(
            port,
            "POST",
            "/saves/save-1/state",
            None,
            r#"{"cash":1200,"stash":[]}"#,
        );
        assert_eq!(code, 200);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["result"], 0);
        // fetch returns exactly what was uploaded
        let (code, body) = call(port, "GET", "/saves/save-1/state", None, "");
        assert_eq!(code, 200);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["cash"], 1200);
        // traversal ids rejected, not resolved
        let (code, _) = call(port, "GET", "/saves/../etc/state", None, "");
        assert_eq!(code, 400);
        let (code, _) = call(port, "POST", "/saves/a%2Fb/state", None, "{}");
        assert_eq!(code, 400);
        // wrong shape rejected
        let (code, _) = call(port, "GET", "/saves/save-1", None, "");
        assert_eq!(code, 400);
    }

    #[test]
    fn key_guard_when_host_api_key_set() {
        let saves = std::env::temp_dir().join(format!(
            "nakama-saves-http-{}-{}",
            std::process::id(),
            "key"
        ));
        let mut cfg = Config::test();
        cfg.saves_dir = saves.to_string_lossy().to_string();
        cfg.host_api_key = "test-key".to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();
        let (code, _) = call(port, "POST", "/saves/save-1/state", Some("wrong"), "{}");
        assert_eq!(code, 401);
        let (code, _) = call(port, "POST", "/saves/save-1/state", None, "{}");
        assert_eq!(code, 401);
        let (code, _) = call(port, "POST", "/saves/save-1/state", Some("test-key"), "{}");
        assert_eq!(code, 200);
    }

    #[test]
    fn settle_accumulates_the_raid_tally() {
        let state = serde_json::json!({
            "schema": 1,
            "user": {"username": "offline", "metadata": {
                "Matches": 11, "Escapes": 6, "Deaths": 5, "K_Human": 7,
                "Looted": 46, "TotalCash": 100
            }}
        });
        // extracted: escape + kills + loot cash all book
        let out = apply_settle(
            &state,
            &serde_json::json!({"outcome": "Extracted", "kills": {"K_Human": 2, "K_SAS": 1},
                                "loot_count": 3, "loot_worth": 50}),
        )
        .unwrap();
        let m = out["user"]["metadata"].as_object().unwrap();
        assert_eq!(m["Matches"], 12);
        assert_eq!(m["Escapes"], 7);
        assert_eq!(m["Deaths"], 5);
        assert_eq!(m["K_Human"], 9);
        assert_eq!(m["K_SAS"], 1);
        assert_eq!(m["Looted"], 49);
        assert_eq!(m["TotalCash"], 150);
        // the rest of the profile rides through untouched
        assert_eq!(out["user"]["username"], "offline");
        // died: death books, loot cash does not
        let died = apply_settle(
            &out,
            &serde_json::json!({"outcome": "Died", "kills": {"K_Human": 1},
                                "loot_count": 2, "loot_worth": 99}),
        )
        .unwrap();
        let m = died["user"]["metadata"].as_object().unwrap();
        assert_eq!(m["Matches"], 13);
        assert_eq!(m["Deaths"], 6);
        assert_eq!(m["Escapes"], 7);
        assert_eq!(m["K_Human"], 10);
        assert_eq!(m["TotalCash"], 150);
        // non-K_ kill keys are ignored; missing stats start at zero
        let left = apply_settle(&state, &serde_json::json!({"outcome": "Left", "kills": {"Cash": 5}}))
            .unwrap();
        let m = left["user"]["metadata"].as_object().unwrap();
        assert!(m.get("Cash").is_none());
        assert_eq!(m["Escapes"], 6); // Left books no escape
        // bad outcome rejected
        assert!(apply_settle(&state, &serde_json::json!({"outcome": "Nonsense"})).is_err());
        assert!(apply_settle(&state, &serde_json::json!({})).is_err());
        // a state without user metadata still settles (starts from zero)
        let bare = apply_settle(&serde_json::json!({"user": {}}), &serde_json::json!({"outcome": "Left"})).unwrap();
        assert_eq!(bare["user"]["metadata"]["Matches"], 1);
    }

    #[test]
    fn settle_route_guards_and_wires_live() {
        let saves = std::env::temp_dir().join(format!(
            "nakama-saves-http-{}-{}",
            std::process::id(),
            "settle"
        ));
        let mut cfg = Config::test();
        cfg.saves_dir = saves.to_string_lossy().to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();

        // unknown save 404s
        let (code, _) = call(port, "POST", "/saves/save-9/settle", None, r#"{"outcome":"Left"}"#);
        assert_eq!(code, 404);
        // seed a save, settle it, read the settled state back
        let seed = serde_json::json!({"user": {"username": "offline", "metadata": {"Matches": 11, "TotalCash": 10}}});
        call(port, "POST", "/saves/save-1/state", None, &seed.to_string());
        let (code, body) = call(
            port,
            "POST",
            "/saves/save-1/settle",
            None,
            r#"{"outcome":"Extracted","kills":{"K_Human":2},"loot_count":3,"loot_worth":40}"#,
        );
        assert_eq!(code, 200);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["metadata"]["Matches"], 12);
        let (_code, body) = call(port, "GET", "/saves/save-1/state", None, "");
        let state = serde_json::from_str::<serde_json::Value>(&body).unwrap();
        assert_eq!(state["user"]["metadata"]["TotalCash"], 50);
        assert_eq!(state["user"]["metadata"]["K_Human"], 2);
        // bad outcome 400s; wrong method 405s; traversal id 400s
        let (code, _) = call(port, "POST", "/saves/save-1/settle", None, r#"{"outcome":"Nope"}"#);
        assert_eq!(code, 400);
        let (code, _) = call(port, "GET", "/saves/save-1/settle", None, "");
        assert_eq!(code, 405);
        let (code, _) = call(port, "POST", "/saves/../etc/settle", None, "{}");
        assert_eq!(code, 400);
        // the tmp write never lingers as a sibling file
        assert!(!saves.join("save-1").join("state.json.tmp").exists());
        std::fs::remove_dir_all(&saves).ok();
    }
}