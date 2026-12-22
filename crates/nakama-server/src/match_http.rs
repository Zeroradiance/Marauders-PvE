//! The native match list surface — the port of the oracle's `api_match.go`
//! `ListMatches` RPC at its grpc-gateway path `GET /v2/match`.
//!
//! The oracle runs the `BeforeListMatches`/`AfterListMatches` hooks around
//! `matchRegistry.ListMatches(...)` and returns `{matches}`. The house's runtime
//! hook set (39 operations x before/after) does not include the match-list
//! operation, so this surface runs without before/after hooks (a documented
//! divergence); it is otherwise a straight read of the match registry.
//!
//! Like the oracle's API methods this is session-gated (the RPC falls to the
//! interceptor's default full-user-auth branch): no token, or an unknown one, is
//! a 401. The list is server-wide, so the caller's identity is only the gate.
//!
//! The route mirrors the oracle's guards in order: the limit guard (default 10,
//! 1..100 → 400), the label/query-not-supported-for-non-authoritative guards,
//! the min/max-size sign guards, and the min<=max guard, then the registry list.
//!
//! Documented divergences from the oracle:
//! - the house's `Match` model carries the oracle's `authoritative`/`label`
//!   fields for wire-shape compatibility, but the house hosts every match itself
//!   so `authoritative` is always true and `label` is always empty (the house has
//!   no per-match label assignment yet);
//! - the `query` filter matches (case-insensitively) against the label, rather
//!   than the oracle's match-query language;
//! - the response carries no cursor (the oracle's `ListMatches` response has
//!   none either); wire keys follow the house's snake_case convention with the
//!   match id emitted as `match_id` and the member count as `size`.

use std::net::TcpStream;

use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// Serialize a match for a response, with the oracle's wire field names.
fn match_to_json(m: &nakama_match::Match) -> Value {
    json!({
        "match_id": m.id,
        "authoritative": m.authoritative,
        "label": m.label,
        "size": m.members.len(),
    })
}

/// Handle a request whose path is the match list route; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // The gateway registers only GET /v2/match; anything else falls through.
    if req.path != "/v2/match" || req.method != "GET" {
        return false;
    }
    // The oracle's ListMatches runs behind the session interceptor's default
    // branch; mirror the gate: no token or an unknown one is a 401.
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

    // The oracle's limit guard: default 10, 1..100.
    let limit = match query_num(&req.query, "limit") {
        None => 10,
        Some(l) if !(1..=100).contains(&l) => {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid limit - limit must be between 1 and 100."}"#,
            );
            return true;
        }
        Some(l) => l as usize,
    };
    let authoritative = http::query_param(&req.query, "authoritative").map(|v| v == "true");
    let label = http::query_param(&req.query, "label");
    let query = http::query_param(&req.query, "query").unwrap_or("");
    let min_size = query_num(&req.query, "min_size");
    let max_size = query_num(&req.query, "max_size");

    // The oracle's label/query-not-supported-for-non-authoritative guards.
    if label.is_some() && authoritative == Some(false) {
        http::respond(
            stream,
            400,
            r#"{"error":"Label filtering is not supported for non-authoritative matches."}"#,
        );
        return true;
    }
    if !query.is_empty() && authoritative == Some(false) {
        http::respond(
            stream,
            400,
            r#"{"error":"Query filtering is not supported for non-authoritative matches."}"#,
        );
        return true;
    }
    // The oracle's min/max-size sign + ordering guards.
    if let Some(min) = min_size {
        if min < 0 {
            http::respond(stream, 400, r#"{"error":"Minimum size must be 0 or above."}"#);
            return true;
        }
    }
    if let Some(max) = max_size {
        if max < 0 {
            http::respond(stream, 400, r#"{"error":"Maximum size must be 0 or above."}"#);
            return true;
        }
    }
    if let (Some(min), Some(max)) = (min_size, max_size) {
        if min > max {
            http::respond(
                stream,
                400,
                r#"{"error":"Maximum size must be greater than or equal to minimum size when both are specified."}"#,
            );
            return true;
        }
    }

    let matches = server.matches.list_matches(
        limit,
        authoritative,
        label,
        min_size.map(|v| v as usize),
        max_size.map(|v| v as usize),
        query,
    );
    let matches_json: Vec<Value> = matches.iter().map(match_to_json).collect();
    http::respond(stream, 200, &json!({"matches": matches_json}).to_string());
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
    fn match_list_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/match", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "GET", "/v2/match", Some("bogus"), &json!({}));
        assert_eq!(status, 401);
        // Non-GET on the path is not the route (falls through to 404).
        let (status, _) = send(port, "POST", "/v2/match", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn match_list_guards_and_listing() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // Seed two matches, one with a member.
        let a = server.matches.create(nakama_match::MatchMode::PvE, 4);
        server.matches.create(nakama_match::MatchMode::PvP, 2);
        server.matches.join(&a, "steam-user-1");
        // Limit guard.
        let (status, body) = send(port, "GET", "/v2/match?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
        // Default listing: both, with the wire field names.
        let (status, body) = send(port, "GET", "/v2/match", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let matches = body.get("matches").and_then(|v| v.as_array()).unwrap();
        assert_eq!(matches.len(), 2);
        assert!(matches[0].get("match_id").is_some());
        assert_eq!(matches[0].get("authoritative").and_then(|v| v.as_bool()), Some(true));
        // Size filter: only the match with a member.
        let (status, body) = send(port, "GET", "/v2/match?min_size=1", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.get("matches").and_then(|v| v.as_array()).unwrap().len(), 1);
        // The non-authoritative label/query guards.
        let (status, body) = send(
            port,
            "GET",
            "/v2/match?authoritative=false&label=x",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Label filtering is not supported for non-authoritative matches.")
        );
        let (status, body) = send(
            port,
            "GET",
            "/v2/match?authoritative=false&query=x",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Query filtering is not supported for non-authoritative matches.")
        );
        // The min>max guard.
        let (status, body) = send(port, "GET", "/v2/match?min_size=5&max_size=1", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Maximum size must be greater than or equal to minimum size when both are specified.")
        );
    }
}