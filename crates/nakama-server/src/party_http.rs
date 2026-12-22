//! The native party list surface — the port of the oracle's `api_party.go`
//! `ListParties` RPC at its grpc-gateway path `GET /v2/party`.
//!
//! The oracle runs the `BeforeListParties`/`AfterListParties` hooks around
//! `partyRegistry.PartyList(...)` and returns `{parties, cursor}`. The house's
//! runtime hook set (39 operations x before/after) does not include the
//! party-list operation, so this surface runs without before/after hooks (a
//! documented divergence); it is otherwise a straight read of the party
//! registry.
//!
//! Like the oracle's API methods this is session-gated (the RPC falls to the
//! interceptor's default full-user-auth branch): no token, or an unknown one, is
//! a 401. The list is server-wide, so the caller's identity is only the gate.
//!
//! Documented divergences from the oracle:
//! - the house's `Party` model carries the oracle's `open`/`hidden`/`max_size`/
//!   `label` fields for wire-shape compatibility, but the house has no
//!   close/join-limit/hidden-visibility mechanism: `open` is always true,
//!   `max_size` is always 0 (unset), and `hidden` is carried but does not gate
//!   the listing;
//! - the `query` filter matches (case-insensitively) against the party name or
//!   label, rather than the oracle's party-metadata query language;
//! - the cursor is a keyset over party id (the next page holds ids strictly
//!   greater); an unknown cursor matches no earlier parties and is not an error
//!   (the oracle's cursor is an opaque encoded value);
//! - wire keys follow the house's snake_case convention, with the party id
//!   emitted as `party_id` to match the oracle's field name.

use std::net::TcpStream;

use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// Serialize a party for a response, with the oracle's wire field names.
fn party_to_json(p: &nakama_match::Party) -> Value {
    json!({
        "party_id": p.id,
        "name": p.name,
        "leader": p.leader,
        "members": p.members,
        "open": p.open,
        "hidden": p.hidden,
        "max_size": p.max_size,
        "label": p.label,
    })
}

/// Handle a request whose path is the party list route; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // The gateway registers only GET /v2/party; anything else falls through.
    if req.path != "/v2/party" || req.method != "GET" {
        return false;
    }
    // The oracle's ListParties runs behind the session interceptor's default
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
    let open = http::query_param(&req.query, "open").map(|v| v == "true");
    let query = http::query_param(&req.query, "query").unwrap_or("");
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");

    let (parties, next_cursor) = server.parties.party_list(limit, open, query, cursor);
    let parties_json: Vec<Value> = parties.iter().map(party_to_json).collect();
    http::respond(
        stream,
        200,
        &json!({"parties": parties_json, "cursor": next_cursor}).to_string(),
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
    fn party_list_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/party", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "GET", "/v2/party", Some("bogus"), &json!({}));
        assert_eq!(status, 401);
        // Non-GET on the path is not the route (falls through to 404).
        let (status, _) = send(port, "POST", "/v2/party", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn party_list_lists_filters_and_paginates() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // Seed three parties through the registry.
        server.parties.create("alpha squad", "steam-user-1");
        server.parties.create("bravo squad", "steam-user-2");
        server.parties.create("charlie squad", "steam-user-3");
        // Limit guard.
        let (status, body) = send(port, "GET", "/v2/party?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
        // Default listing: all three, with the wire field names.
        let (status, body) = send(port, "GET", "/v2/party", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let parties = body.get("parties").and_then(|v| v.as_array()).unwrap();
        assert_eq!(parties.len(), 3);
        assert!(parties[0].get("party_id").is_some());
        assert_eq!(parties[0].get("open").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(parties[0].get("max_size").and_then(|v| v.as_i64()), Some(0));
        // Query filter (case-insensitive name match).
        let (status, body) = send(port, "GET", "/v2/party?query=bRA", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let parties = body.get("parties").and_then(|v| v.as_array()).unwrap();
        assert_eq!(parties.len(), 1);
        assert_eq!(parties[0].get("name").and_then(|v| v.as_str()), Some("bravo squad"));
        // Pagination: limit 2 -> first two + a cursor, then the third.
        let (status, body) = send(port, "GET", "/v2/party?limit=2", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let cursor = body.get("cursor").and_then(|v| v.as_str()).unwrap().to_string();
        assert!(!cursor.is_empty());
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/party?limit=2&cursor={cursor}"),
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("parties").and_then(|v| v.as_array()).unwrap().len(), 1);
        assert_eq!(body.get("cursor").and_then(|v| v.as_str()), Some(""));
    }
}