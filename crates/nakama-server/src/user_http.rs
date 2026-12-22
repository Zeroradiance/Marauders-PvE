//! The native user surface — the port of the oracle's `api_user.go` handler at
//! its grpc-gateway path:
//!
//! - `GET /v2/user` — `GetUsers` (repeated `ids` / `usernames` / `facebook_ids`
//!   query params), the account-lookup sibling of the friend/group user-object
//!   joins.
//!
//! The oracle's `GetUsers` runs: the `BeforeGetUsers` hook, then a short-circuit
//! — when `ids`, `usernames`, and `facebook_ids` are all empty it returns an
//! empty `Users` (a 200, not an error) — then validates every id as a uuid
//! (`InvalidArgument "ID '<id>' is not a valid system ID."` on a malformed one),
//! then queries the `users` table with `id = ANY(...) OR username = ANY(...) OR
//! facebook_id = ANY(...)`, fills the online flag from the status registry, and
//! returns the user records.
//!
//! Like the oracle's API methods this is session-gated (the `GetUsers` RPC falls
//! to the interceptor's default full-user-auth branch): no token, or an unknown
//! one, is a 401.
//!
//! Documented divergences from the oracle:
//! - group/user ids are the house's seq strings, not uuids, so the oracle's
//!   `uuid.FromString` validation ("ID '...' is not a valid system ID.") is
//!   skipped — an unknown id simply matches no account, exactly like the
//!   oracle's valid-but-nonexistent uuid;
//! - the house's auth store tracks no `facebook_id` column, so `facebook_ids`
//!   matches nothing (the oracle's facebook-id branch is inert here);
//! - there is no status registry, so the `online` flag is always false (the
//!   oracle fills it from the presence registry);
//! - the returned user object is the house's lean record — `id`/`username`/
//!   `display_name`/`avatar_url`/`lang_tag` plus `online` — rather than the
//!   oracle's full `User` message (no metadata, social ids, edge_count, wallet,
//!   or timestamps, which the house's `Account` does not track);
//! - a user matched by both an `id` and a `username` appears once (the oracle's
//!   single-row `OR` query dedups the same way); lookup order is ids first, then
//!   usernames;
//! - query values are used raw (not URL-decoded), matching `http::query_param`.

use std::collections::HashSet;
use std::net::TcpStream;

use serde_json::{json, Value};

use nakama_protocol::Account;

use crate::http::{self, Request};
use crate::Server;

/// All values of a repeated query parameter (raw, not URL-decoded, matching
/// `http::query_param`'s single-value sibling).
fn query_all(query: &str, key: &str) -> Vec<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(k, _)| *k == key)
        .map(|(_, v)| v.to_string())
        .collect()
}

/// The lean user record the house's native surfaces emit for an account.
fn user_object(acc: &Account) -> Value {
    json!({
        "id": acc.user_id,
        "username": acc.username,
        "display_name": acc.display_name.clone().unwrap_or_default(),
        "avatar_url": acc.avatar_url.clone().unwrap_or_default(),
        "lang_tag": acc.lang_tag.clone().unwrap_or_default(),
        "online": false,
    })
}

/// Handle a request whose path is the user route; returns true when the path
/// was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // The gateway registers only GET /v2/user; anything else falls through.
    if req.path != "/v2/user" || req.method != "GET" {
        return false;
    }
    // The oracle's GetUsers RPC runs behind the session interceptor's default
    // branch; mirror the gate: no token or an unknown one is a 401.
    let token = http::query_param(&req.query, "token")
        .map(|s| s.to_string())
        .or_else(|| {
            http::header(&req.headers, "authorization")
                .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
        });
    // GetUsers does not filter by the caller — any authenticated session may look
    // up any users — so the session is purely the gate here.
    let session = token.as_deref().and_then(|tok| server.auth.session(tok).ok());
    if session.is_none() {
        http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
        return true;
    }

    let ids = query_all(&req.query, "ids");
    let usernames = query_all(&req.query, "usernames");
    let facebook_ids = query_all(&req.query, "facebook_ids");

    // The oracle's short-circuit: no filters at all is an empty Users (200).
    if ids.is_empty() && usernames.is_empty() && facebook_ids.is_empty() {
        http::respond(stream, 200, r#"{"users":[]}"#);
        return true;
    }

    // Resolve the matched accounts: by id, then by username (facebook_ids is
    // inert — the house tracks no facebook_id). Dedup by user id so a user
    // matching both an id and a username appears once, as the oracle's single-row
    // OR query does.
    let accounts = server.auth.list_users();
    let mut users = Vec::new();
    let mut seen = HashSet::new();
    for id in &ids {
        if let Some(acc) = accounts.iter().find(|a| &a.user_id == id) {
            if seen.insert(acc.user_id.clone()) {
                users.push(user_object(acc));
            }
        }
    }
    for username in &usernames {
        if let Some(acc) = accounts.iter().find(|a| &a.username == username) {
            if seen.insert(acc.user_id.clone()) {
                users.push(user_object(acc));
            }
        }
    }

    http::respond(stream, 200, &json!({"users": users}).to_string());
    true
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
    fn user_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-1", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-1", Some("bogus"), &json!({}));
        assert_eq!(status, 401);
        // Non-GET methods on the path are not the user route (fall through).
        let (status, _) = send(port, "POST", "/v2/user", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn get_users_empty_when_no_filters() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let (status, body) = send(port, "GET", "/v2/user", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.get("users").and_then(|v| v.as_array()).unwrap().len(), 0);
    }

    #[test]
    fn get_users_by_id_and_username_dedup() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        session_for(port, "user-2", "bob");
        // By id.
        let (status, body) = send(port, "GET", "/v2/user?ids=steam-user-1", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let users = body.get("users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].get("id").and_then(|v| v.as_str()), Some("steam-user-1"));
        assert_eq!(users[0].get("username").and_then(|v| v.as_str()), Some("alice"));
        assert_eq!(users[0].get("online").and_then(|v| v.as_bool()), Some(false));
        // By username.
        let (status, body) = send(port, "GET", "/v2/user?usernames=bob", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let users = body.get("users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].get("username").and_then(|v| v.as_str()), Some("bob"));
        // Both filters, plus an unknown id: alice (id) + bob (username), deduped.
        let (status, body) = send(
            port,
            "GET",
            "/v2/user?ids=steam-user-1&ids=steam-user-999&usernames=bob",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        let users = body.get("users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 2);
        // A user matched by both an id and a username appears once.
        let (status, body) = send(
            port,
            "GET",
            "/v2/user?ids=steam-user-1&usernames=alice",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        let users = body.get("users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 1);
    }

    #[test]
    fn get_users_facebook_ids_inert() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // The house tracks no facebook_id, so the branch matches nothing.
        let (status, body) = send(
            port,
            "GET",
            "/v2/user?facebook_ids=12345",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("users").and_then(|v| v.as_array()).unwrap().len(), 0);
    }
}