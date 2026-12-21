//! The raid-AI host API — the wire surface a raid host / PvEBridge uses to
//! drive the server-side AI: open a raid session (bot roster from the pak
//! catalog), feed perception atoms and `ERaidGOAPEvent`s, pull ticks, report
//! kills. This is the backend half of the ORBIT/SAIN pattern: server-side
//! state and decisions, thin consumer execution.
//!
//! Guarded by a shared key (`MARAUDERS_HOST_API_KEY`, presented as the
//! `x-raid-ai-key` header). Fail-closed: with no key configured the surface
//! is disabled, never open by default; a missing AI catalog is a 503.

use std::net::TcpStream;

use nakama_ai::atoms::GoapEvent;
use nakama_ai::session::RaidAiManager;
use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

/// Handle a request whose path starts with `/raid-ai`; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/raid-ai") {
        return false;
    }
    let Some(manager) = server.raid_ai.as_ref() else {
        http::respond(
            stream,
            503,
            r#"{"error":"raid ai catalog not loaded (set MARAUDERS_AI_DATA_DIR)"}"#,
        );
        return true;
    };
    if server.config.host_api_key.is_empty() {
        http::respond(
            stream,
            401,
            r#"{"error":"raid ai host api disabled (set MARAUDERS_HOST_API_KEY)"}"#,
        );
        return true;
    }
    let key = http::header(&req.headers, "x-raid-ai-key").unwrap_or("");
    if key != server.config.host_api_key {
        http::respond(stream, 401, r#"{"error":"bad raid ai host api key"}"#);
        return true;
    }
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    route(req.method.as_str(), &req.path, manager, stream, body)
}

fn event_of(name: &str) -> Option<GoapEvent> {
    match name {
        "None" => Some(GoapEvent::None),
        "SeenPlayer" => Some(GoapEvent::SeenPlayer),
        "HearPlayer" => Some(GoapEvent::HearPlayer),
        "BeenDamaged" => Some(GoapEvent::BeenDamaged),
        "LostPlayer" => Some(GoapEvent::LostPlayer),
        "FoundPlayer" => Some(GoapEvent::FoundPlayer),
        _ => None,
    }
}

fn slot_of(body: &Value) -> Option<u32> {
    body.get("slot").and_then(|v| v.as_u64()).map(|v| v as u32)
}

fn now_of(body: &Value) -> Option<u64> {
    body.get("now").and_then(|v| v.as_u64())
}

fn route(
    method: &str,
    path: &str,
    manager: &RaidAiManager,
    stream: &mut TcpStream,
    body: Value,
) -> bool {
    let rest = path.strip_prefix("/raid-ai").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match (method, segs.as_slice()) {
        ("GET", ["sessions"]) => {
            http::respond(stream, 200, &json!({"sessions": manager.list()}).to_string());
        }
        ("POST", ["sessions"]) => {
            let match_id = body.get("match_id").and_then(|v| v.as_str()).unwrap_or("");
            let loadouts: Vec<String> = body
                .get("loadouts")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            if match_id.is_empty() || loadouts.is_empty() {
                http::respond(
                    stream,
                    400,
                    r#"{"error":"match_id and a non-empty loadouts list are required"}"#,
                );
            } else {
                match manager.open(match_id, &loadouts) {
                    Ok(opened) => {
                        http::respond(stream, 200, &json!({"opened": opened}).to_string());
                    }
                    Err(e) => {
                        http::respond(stream, 400, &json!({"error": e}).to_string());
                    }
                }
            }
        }
        ("GET", ["sessions", id]) => match manager.snapshot(id) {
            Some(snap) => http::respond(stream, 200, &snap.to_string()),
            None => http::respond(stream, 400, &json!({"error": "no such session"}).to_string()),
        },
        ("DELETE", ["sessions", id]) => {
            http::respond(stream, 200, &json!({"closed": manager.close(id)}).to_string());
        }
        ("POST", ["sessions", id, "kill"]) => {
            let (Some(slot), Some(now)) = (slot_of(&body), now_of(&body)) else {
                http::respond(stream, 400, r#"{"error":"slot and now are required"}"#);
                return true;
            };
            match manager.kill(id, slot, now) {
                Ok(()) => http::respond(stream, 200, r#"{"ok":true}"#),
                Err(e) => http::respond(stream, 400, &json!({"error": e}).to_string()),
            }
        }
        ("POST", ["sessions", id, "event"]) => {
            let Some(slot) = slot_of(&body) else {
                http::respond(stream, 400, r#"{"error":"slot is required"}"#);
                return true;
            };
            let Some(event) =
                body.get("event").and_then(|v| v.as_str()).and_then(event_of)
            else {
                http::respond(
                    stream,
                    400,
                    r#"{"error":"event must be one of None/SeenPlayer/HearPlayer/BeenDamaged/LostPlayer/FoundPlayer"}"#,
                );
                return true;
            };
            match manager.inject_event(id, slot, event) {
                Ok(()) => http::respond(stream, 200, r#"{"ok":true}"#),
                Err(e) => http::respond(stream, 400, &json!({"error": e}).to_string()),
            }
        }
        ("POST", ["sessions", id, "atom"]) => {
            let Some(slot) = slot_of(&body) else {
                http::respond(stream, 400, r#"{"error":"slot is required"}"#);
                return true;
            };
            let Some(atom) = body.get("atom").and_then(|v| v.as_str()) else {
                http::respond(stream, 400, r#"{"error":"atom is required"}"#);
                return true;
            };
            let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            let current = body.get("current").and_then(|v| v.as_bool()).unwrap_or(false);
            match manager.set_atom(id, slot, atom, on, current) {
                Ok(()) => http::respond(stream, 200, r#"{"ok":true}"#),
                Err(e) => http::respond(stream, 400, &json!({"error": e}).to_string()),
            }
        }
        ("POST", ["sessions", id, "tick"]) => {
            let Some(now) = now_of(&body) else {
                http::respond(stream, 400, r#"{"error":"now is required"}"#);
                return true;
            };
            match manager.tick(id, now) {
                Ok(snap) => http::respond(stream, 200, &snap.to_string()),
                Err(e) => http::respond(stream, 400, &json!({"error": e}).to_string()),
            }
        }
        _ => {
            http::respond(stream, 404, r#"{"error":"not found"}"#);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http;
    use std::io::{BufRead, Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;

    /// Synthetic AI table fixture (same shape as the pak export).
    fn fixture_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("nakama-raid-ai-http-{}-{}", std::process::id(), tag));
        std::fs::create_dir_all(dir.join("AI")).unwrap();
        std::fs::create_dir_all(dir.join("Blueprints/NodeSystem")).unwrap();
        std::fs::write(dir.join("AI/AIGoals.json"), r#"{"rows":{"G_Rush":{}}}"#).unwrap();
        std::fs::write(
            dir.join("AI/AIActionsTable.json"),
            r#"{"rows":{"Rusher":{"AIBrain":-140}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("Blueprints/NodeSystem/MasterAILoadouts.json"),
            r#"{"rows":{
                "Raider01":{"TeamNumber":1,"MaxHealth":85,"RespawnTimeInSeconds":200,"AIActionsRowname":"Rusher"},
                "Raider09":{"TeamNumber":2,"MaxHealth":200,"RespawnTimeInSeconds":300,"AIActionsRowname":"Rusher"}
            }}"#,
        )
        .unwrap();
        dir
    }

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
    fn host_api_is_key_guarded_and_drives_sessions() {
        let dir = fixture_dir("live");
        let mut cfg = Config::test();
        cfg.ai_data_dir = dir.to_string_lossy().to_string();
        cfg.host_api_key = "test-key".to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();

        // wrong key rejected
        let (code, _) = call(port, "GET", "/raid-ai/sessions", Some("wrong"), "{}");
        assert_eq!(code, 401);
        // no key rejected
        let (code, _) = call(port, "GET", "/raid-ai/sessions", None, "{}");
        assert_eq!(code, 401);
        // open a two-bot session
        let (code, body) = call(
            port,
            "POST",
            "/raid-ai/sessions",
            Some("test-key"),
            r#"{"match_id":"raid-1","loadouts":["Raider01","Raider09"]}"#,
        );
        assert_eq!(code, 200);
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["opened"], 2);
        // unknown loadout rejected, not dropped
        let (code, _) = call(
            port,
            "POST",
            "/raid-ai/sessions",
            Some("test-key"),
            r#"{"match_id":"raid-2","loadouts":["Nope"]}"#,
        );
        assert_eq!(code, 400);
        // tick returns the roster snapshot
        let (code, body) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/tick",
            Some("test-key"),
            r#"{"now":10}"#,
        );
        assert_eq!(code, 200);
        let snap = serde_json::from_str::<Value>(&body).unwrap();
        assert_eq!(snap["bots"].as_array().unwrap().len(), 2);
        // perception feeds accepted
        let (code, _) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/atom",
            Some("test-key"),
            r#"{"slot":0,"atom":"Brain_ImIMoving","on":true,"current":true}"#,
        );
        assert_eq!(code, 200);
        let (code, _) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/event",
            Some("test-key"),
            r#"{"slot":0,"event":"SeenPlayer"}"#,
        );
        assert_eq!(code, 200);
        let (code, _) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/event",
            Some("test-key"),
            r#"{"slot":0,"event":"Nonsense"}"#,
        );
        assert_eq!(code, 400);
        // kill -> down -> respawn at loadout respawn time (200s)
        let (code, _) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/kill",
            Some("test-key"),
            r#"{"slot":0,"now":100}"#,
        );
        assert_eq!(code, 200);
        let (_, body) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/tick",
            Some("test-key"),
            r#"{"now":299}"#,
        );
        let snap = serde_json::from_str::<Value>(&body).unwrap();
        assert_eq!(snap["bots"][0]["alive"], false);
        let (_, body) = call(
            port,
            "POST",
            "/raid-ai/sessions/raid-1/tick",
            Some("test-key"),
            r#"{"now":300}"#,
        );
        let snap = serde_json::from_str::<Value>(&body).unwrap();
        assert_eq!(snap["bots"][0]["alive"], true);
        // list shows the session; close removes it
        let (_, body) = call(port, "GET", "/raid-ai/sessions", Some("test-key"), "{}");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["sessions"],
            serde_json::json!(["raid-1"])
        );
        let (_, body) = call(port, "DELETE", "/raid-ai/sessions/raid-1", Some("test-key"), "{}");
        assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["closed"], true);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn host_api_disabled_without_key_and_503_without_catalog() {
        let dir = fixture_dir("nokey");
        let mut cfg = Config::test();
        cfg.ai_data_dir = dir.to_string_lossy().to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();
        // key unset -> fail-closed 401 even with a correct-looking header
        let (code, _) = call(port, "GET", "/raid-ai/sessions", Some("test-key"), "{}");
        assert_eq!(code, 401);
        std::fs::remove_dir_all(&dir).ok();

        // no catalog -> 503 (key set so the catalog check is what trips)
        let mut cfg = Config::test();
        cfg.host_api_key = "test-key".to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = http::spawn(server, 0).unwrap();
        let (code, _) = call(port, "GET", "/raid-ai/sessions", Some("test-key"), "{}");
        assert_eq!(code, 503);
    }
}