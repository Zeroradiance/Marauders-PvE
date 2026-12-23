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
    let id = match segs.as_slice() {
        [id, "state"] if valid_id(id) => *id,
        _ => {
            http::respond(stream, 400, r#"{"error":"expected /saves/<id>/state"}"#);
            return true;
        }
    };
    let path = std::path::Path::new(&server.config.saves_dir)
        .join(id)
        .join("state.json");
    match req.method.as_str() {
        "GET" => match std::fs::read(&path) {
            Ok(bytes) => http::respond(
                stream,
                200,
                &String::from_utf8_lossy(&bytes),
            ),
            Err(_) => http::respond(stream, 404, &json!({"error": "no such save"}).to_string()),
        },
        "POST" => {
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
        _ => http::respond(stream, 405, r#"{"error":"method not allowed"}"#),
    }
    true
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
}