//! The native matchmaker stats surface — the port of the oracle's
//! `api_matchmaker.go` `GetMatchmakerStats` RPC at its grpc-gateway path
//! `GET /v2/matchmaker/stats`.
//!
//! The oracle runs the `BeforeGetMatchmakerStats`/`AfterGetMatchmakerStats`
//! hooks around `matchmaker.GetStats()` and returns the stats. The house's
//! runtime hook set (39 operations x before/after) does not include the
//! matchmaker-stats operation, so this surface runs without before/after hooks
//! (a documented divergence); it is otherwise a straight read of the matchmaker
//! state.
//!
//! Like the oracle's API methods this is session-gated (the RPC falls to the
//! interceptor's default full-user-auth branch): no token, or an unknown one, is
//! a 401. The stats are server-wide, so the caller's identity is only the gate.
//!
//! Documented divergences from the oracle:
//! - the oracle's `MatchmakerStats` also carries a per-match `completions`
//!   list; the house tracks no completion stats, so `completions` is always an
//!   empty array (kept for wire-shape compatibility);
//! - `ticket_count` counts the tickets currently in the queue (Searching), and
//!   `oldest_ticket_create_time` is the creation time of the oldest of them, as
//!   a unix-second integer (the house convention) rather than the oracle's
//!   RFC3339 timestamp;
//! - wire keys follow the house's snake_case convention (the proto would emit
//!   camelCase).

use std::net::TcpStream;

use serde_json::json;

use crate::http::{self, Request};
use crate::Server;

/// Handle a request whose path is the matchmaker stats route; returns true when
/// the path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // The gateway registers only GET /v2/matchmaker/stats; anything else falls
    // through.
    if req.path != "/v2/matchmaker/stats" || req.method != "GET" {
        return false;
    }
    // The oracle's GetMatchmakerStats runs behind the session interceptor's
    // default branch; mirror the gate: no token or an unknown one is a 401. The
    // stats are server-wide, so the session is only the gate (never read).
    let token = http::query_param(&req.query, "token")
        .map(|s| s.to_string())
        .or_else(|| {
            http::header(&req.headers, "authorization")
                .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
        });
    if token.as_deref().and_then(|tok| server.auth.session(tok).ok()).is_none() {
        http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
        return true;
    }

    let stats = server.matchmaker.get_stats();
    http::respond(
        stream,
        200,
        &json!({
            "ticket_count": stats.ticket_count,
            "oldest_ticket_create_time": stats.oldest_ticket_create_time,
            "completions": [],
        })
        .to_string(),
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http::spawn;
    use serde_json::{json, Value};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;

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

    fn session_for(port: u16, id: &str, username: &str) -> String {
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/steam",
            None,
            &json!({"id": id, "username": username}),
        );
        assert_eq!(status, 200);
        body.get("token").and_then(|v| v.as_str()).unwrap().to_string()
    }

    #[test]
    fn matchmaker_stats_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/matchmaker/stats", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "GET", "/v2/matchmaker/stats", Some("bogus"), &json!({}));
        assert_eq!(status, 401);
        // Non-GET on the path is not the route (falls through to 404).
        let (status, _) = send(port, "POST", "/v2/matchmaker/stats", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn matchmaker_stats_reflects_the_queue() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // Empty matchmaker.
        let (status, body) = send(port, "GET", "/v2/matchmaker/stats", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.get("ticket_count").and_then(|v| v.as_i64()), Some(0));
        assert_eq!(body.get("oldest_ticket_create_time"), Some(&Value::Null));
        assert_eq!(body.get("completions").and_then(|v| v.as_array()).unwrap().len(), 0);
        // Open two tickets, then read again.
        server.matchmaker.open_ticket("steam-user-1", None, nakama_match::MatchMode::PvE);
        server.matchmaker.open_ticket("steam-user-2", None, nakama_match::MatchMode::PvE);
        let (status, body) = send(port, "GET", "/v2/matchmaker/stats", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.get("ticket_count").and_then(|v| v.as_i64()), Some(2));
        assert!(body.get("oldest_ticket_create_time").and_then(|v| v.as_i64()).unwrap() > 0);
    }
}