//! The native notification surface — the port of the oracle's
//! `api_notification.go` handlers, at the grpc-gateway paths apigrpc.proto
//! declares:
//!
//! - `GET /v2/notification` — `ListNotifications` for the session user (limit
//!   default 1, 1..100 guard; the `cacheable_cursor` query param; the response
//!   is the oracle's `NotificationList` with its cacheable cursor),
//! - `DELETE /v2/notification` — `DeleteNotifications` (the body carries
//!   `{ids: [...]}`; an empty id list short-circuits to success before the
//!   core, as the oracle does).
//!
//! Like the oracle's API methods these are session-gated: no token, or an
//! unknown one, is a 401. Error statuses mirror the gateway's default gRPC
//! mapping with the oracle's own texts; note the oracle's API layer swallows
//! every list error (the core's "Malformed cursor was used." included) into
//! `Internal` "Error retrieving notifications.", which is mirrored here.
//!
//! Documented divergences from the oracle (see `nakama-core`'s
//! `notification` module header for the store-level ones): the cursor is
//! base64url(JSON) rather than gob, `create_time` is unix seconds rather than
//! the REST ISO string, and ids are the house's seq strings rather than
//! uuids.

use std::net::TcpStream;

use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// Handle a request whose path starts with `/v2/notification`; returns true
/// when the path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/v2/notification") {
        return false;
    }
    // The oracle's API methods run behind the session interceptor; mirror the
    // gate: no token or an unknown one is a 401.
    let token = http::query_param(&req.query, "token")
        .map(|s| s.to_string())
        .or_else(|| {
            http::header(&req.headers, "authorization")
                .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
        });
    let session = token.as_deref().and_then(|tok| server.auth.session(tok).ok());
    let Some(session) = session else {
        http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
        return true;
    };
    let segs: Vec<&str> = req
        .path
        .strip_prefix("/v2/notification")
        .unwrap_or("")
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", []) => list(stream, server, req, &session.user_id),
        ("DELETE", []) => {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let ids: Vec<String> = body
                .get("ids")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            // The oracle short-circuits an empty id list before the core.
            if !ids.is_empty() {
                server.notifications.delete(&session.user_id, &ids);
            }
            http::respond(stream, 200, "{}")
        }
        _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
    }
    true
}

/// `ListNotifications`: the oracle's limit rules (default 1, 1..100) and the
/// cacheable-cursor pass-through.
fn list(stream: &mut TcpStream, server: &Server, req: &Request, user_id: &str) {
    let limit = match query_num(&req.query, "limit") {
        None => 1,
        Some(l) if !(1..=100).contains(&l) => {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid limit - limit must be between 1 and 100."}"#,
            );
            return;
        }
        Some(l) => l as usize,
    };
    let cursor = http::query_param(&req.query, "cacheable_cursor").unwrap_or("");
    match server.notifications.list(user_id, limit, cursor) {
        Ok(list) => http::respond(stream, 200, &json!(list).to_string()),
        // The oracle's API layer swallows every list error (the core's
        // "Malformed cursor was used." included) into Internal.
        Err(_) => http::respond(stream, 500, r#"{"error":"Error retrieving notifications."}"#),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http::spawn;
    use serde_json::Value;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn now_secs() -> i64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
    }

    fn booted() -> (Arc<Server>, u16) {
        let server = Arc::new(Server::boot(Config::test()));
        let port = spawn(server.clone(), 0).unwrap();
        (server, port)
    }

    fn send(port: u16, method: &str, path: &str, token: Option<&str>, body: &Value) -> (u16, Value) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n"
        );
        if let Some(t) = token {
            req.push_str(&format!("Authorization: Bearer {t}\r\n"));
        }
        let body_str = body.to_string();
        req.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n{}",
            body_str.len(),
            body_str
        ));
        stream.write_all(req.as_bytes()).unwrap();
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        let status: u16 = status_line.split_whitespace().nth(1).unwrap().parse().unwrap();
        loop {
            let mut h = String::new();
            reader.read_line(&mut h).unwrap();
            if h.trim().is_empty() {
                break;
            }
        }
        let mut body = String::new();
        reader.read_to_string(&mut body).unwrap();
        (status, serde_json::from_str(&body).unwrap_or(Value::Null))
    }

    fn session_token(port: u16) -> String {
        let (status, body) =
            send(port, "POST", "/v2/account/steam", None, &json!({"id": "user-1"}));
        assert_eq!(status, 200);
        body.get("token").and_then(|v| v.as_str()).unwrap().to_string()
    }

    #[test]
    fn notification_surface_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/notification", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "DELETE", "/v2/notification", None, &json!({"ids": []}));
        assert_eq!(status, 401);
    }

    #[test]
    fn list_and_delete_flow() {
        let (server, port) = booted();
        let token = session_token(port); // steam-user-1
        let user = "steam-user-1".to_string();
        // seed three notifications through the store
        for i in 0..3 {
            server.notifications.send(
                std::slice::from_ref(&user),
                &format!("s{i}"),
                "{}",
                i,
                "",
                now_secs(),
            );
        }
        // default limit is 1
        let (status, body) = send(port, "GET", "/v2/notification", Some(&token), &json!({}));
        assert_eq!(status, 200);
        let notes = body.get("notifications").and_then(|v| v.as_array()).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].get("code").and_then(|v| v.as_i64()), Some(0));
        assert!(notes[0].get("persistent").and_then(|v| v.as_bool()).unwrap());
        let cursor = body.get("cacheable_cursor").and_then(|v| v.as_str()).unwrap().to_string();
        assert!(!cursor.is_empty());
        // follow the cursor to the rest
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/notification?cacheable_cursor={cursor}&limit=2"),
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(
            body.get("notifications").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(2)
        );
        // limit guard
        let (status, body) =
            send(port, "GET", "/v2/notification?limit=0", Some(&token), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
        // delete one, then the list shrinks
        let first_id = notes[0].get("id").and_then(|v| v.as_str()).unwrap().to_string();
        let (status, _) = send(
            port,
            "DELETE",
            "/v2/notification",
            Some(&token),
            &json!({"ids": [first_id]}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(
            port,
            "GET",
            "/v2/notification?limit=10",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(
            body.get("notifications").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(2)
        );
        // empty id list short-circuits to success
        let (status, _) = send(
            port,
            "DELETE",
            "/v2/notification",
            Some(&token),
            &json!({"ids": []}),
        );
        assert_eq!(status, 200);
    }
}