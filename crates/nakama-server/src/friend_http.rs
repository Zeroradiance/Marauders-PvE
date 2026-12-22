//! The native friend surface — the port of the oracle's `api_friend.go`
//! handlers, at the grpc-gateway paths apigrpc.proto declares:
//!
//! - `GET /v2/friend` — `ListFriends` (limit default 1000, 1..1000 guard;
//!   optional `state` filter 0..3; `cursor`),
//! - `GET /v2/friend/friends` — `ListFriendsOfFriends` (limit default 10,
//!   1..100 guard; `cursor`),
//! - `POST /v2/friend` — `AddFriends` (`{ids, usernames, metadata}` body; an
//!   empty id+username list short-circuits to success before the core),
//! - `DELETE /v2/friend` — `DeleteFriends` (same body shape; unlike the add
//!   and block routes, an unresolvable id/username set returns success, the
//!   oracle's log-and-return-empty path),
//! - `POST /v2/friend/block` — `BlockFriends`,
//! - `POST /v2/friend/steam` / `POST /v2/friend/facebook` — the social friend
//!   imports (the gateway binds the whole body to the `account` field).
//!
//! Like the oracle's API methods these are session-gated: no token, or an
//! unknown one, is a 401. Error statuses mirror the gateway's default gRPC
//! mapping (grpc-gateway v2 `HTTPStatusFromCode`: InvalidArgument → 400,
//! Unauthenticated → 401, FailedPrecondition → 400 — deliberately not 412)
//! with the oracle's own texts.
//!
//! Documented divergences from the oracle (see the `nakama-core` `friend`
//! module header for the store-level ones):
//! - the oracle validates friend ids as uuids (`Invalid user ID '<id>'.`);
//!   the house's ids are seq strings, so no format check is made — an unknown
//!   id reaches the store, which skips it silently, exactly the oracle's
//!   behaviour for a valid-but-nonexistent uuid;
//! - wire keys follow the house's snake_case convention (the proto emits
//!   camelCase), and a Friend's `user` object is the lean auth-account join
//!   (id/username/display_name) rather than the oracle's full User message;
//!   edges whose destination account is gone are dropped, as the oracle's
//!   inner join does;
//! - the social imports cannot reach external social APIs offline:
//!   `POST /v2/friend/steam` always returns the oracle's unconfigured-server
//!   error (FailedPrecondition "Steam authentication is not configured." →
//!   400), and `POST /v2/friend/facebook` returns the token-required error
//!   when no token is given, else the oracle's offline Graph-API failure mode
//!   (Unauthenticated "Could not authenticate Facebook profile." → 401).

use std::net::TcpStream;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use nakama_protocol::Session;

use crate::http::{self, Request};
use crate::Server;

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// The lean user object the oracle's Friend / FriendOfFriend messages carry:
/// the house joins the auth account instead of emitting the full User record.
/// `None` when the account is gone — the caller drops the row, as the oracle's
/// inner join does.
fn user_object(server: &Server, user_id: &str) -> Option<Value> {
    let acc = server.auth.get_user(user_id).ok()?;
    Some(json!({
        "id": acc.user_id,
        "username": acc.username,
        "display_name": acc.display_name.unwrap_or_default(),
    }))
}

/// Handle a request whose path starts with `/v2/friend`; returns true when
/// the path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/v2/friend") {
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
        .strip_prefix("/v2/friend")
        .unwrap_or("")
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", []) => list(stream, server, req, &session),
        ("GET", ["friends"]) => friends_of_friends(stream, server, req, &session),
        ("POST", []) => add(stream, server, req, &session),
        ("POST", ["block"]) => block(stream, server, req, &session),
        ("DELETE", []) => delete(stream, server, req, &session),
        ("POST", ["steam"]) => {
            // The oracle's unconfigured-server path: no publisher key / app id
            // (the house never configures a social client), so this is the
            // faithful offline answer — FailedPrecondition maps to 400.
            http::respond(stream, 400, r#"{"error":"Steam authentication is not configured."}"#);
        }
        ("POST", ["facebook"]) => facebook_import(stream, req),
        _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
    }
    true
}

/// `ListFriends`: the oracle's limit/state guards, then the store page with
/// the user-object join.
fn list(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session) {
    let limit = match query_num(&req.query, "limit") {
        None => 1000,
        Some(l) if !(1..=1000).contains(&l) => {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid limit - limit must be between 1 and 1000."}"#,
            );
            return;
        }
        Some(l) => l as usize,
    };
    let state = match http::query_param(&req.query, "state") {
        None => None,
        Some(v) => match v.parse::<i32>() {
            Ok(s) if (0..=3).contains(&s) => Some(s),
            // Out of range or unparseable: the oracle's guard text.
            _ => {
                http::respond(
                    stream,
                    400,
                    r#"{"error":"Invalid state - state must be between 0 and 3."}"#,
                );
                return;
            }
        },
    };
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    match server.friends.list(&session.user_id, limit, state, cursor) {
        Ok(page) => {
            let mut friends = Vec::new();
            for edge in &page.edges {
                let Some(user) = user_object(server, &edge.destination) else { continue };
                friends.push(json!({
                    "user": user,
                    "state": edge.state,
                    "update_time": edge.update_time,
                    "metadata": edge.metadata,
                }));
            }
            http::respond(
                stream,
                200,
                &json!({"friends": friends, "cursor": page.cursor}).to_string(),
            );
        }
        // The oracle maps ErrFriendInvalidCursor to InvalidArgument; the house
        // store's only error is that one, so the Internal branch has no
        // reachable case here (the oracle's text: "Error while trying to list
        // friends.").
        Err(_) => http::respond(stream, 400, r#"{"error":"Cursor is invalid."}"#),
    }
}

/// `ListFriendsOfFriends`: the oracle's limit guard (default 10, 1..100), then
/// the store page with the user-object join.
fn friends_of_friends(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session) {
    let limit = match query_num(&req.query, "limit") {
        None => 10,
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
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    match server.friends.friends_of_friends(&session.user_id, limit, cursor) {
        Ok(page) => {
            let mut fof = Vec::new();
            for pair in &page.pairs {
                // Accounts deleted between the edge probe and the user fetch
                // are skipped, as the oracle does.
                let Some(user) = user_object(server, &pair.user_id) else { continue };
                fof.push(json!({"referrer": pair.referrer, "user": user}));
            }
            http::respond(
                stream,
                200,
                &json!({"friends_of_friends": fof, "cursor": page.cursor}).to_string(),
            );
        }
        Err(_) => http::respond(stream, 400, r#"{"error":"Cursor is invalid."}"#),
    }
}

/// The `{ids, usernames}` body shape shared by the add/delete/block routes,
/// with the self/empty gates applied in the oracle's order (ids first, then
/// usernames). `self_text` is the route's own self-rejection text.
fn parse_targets(
    stream: &mut TcpStream,
    body: &Value,
    session: &Session,
    self_text: &str,
) -> Option<(Vec<String>, Vec<String>)> {
    let field = |key: &str| -> Vec<String> {
        body.get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let ids = field("ids");
    let usernames = field("usernames");
    for id in &ids {
        if id == &session.user_id {
            http::respond(stream, 400, &format!(r#"{{"error":"{self_text}"}}"#));
            return None;
        }
    }
    for u in &usernames {
        if u.is_empty() {
            http::respond(stream, 400, r#"{"error":"Username must not be empty."}"#);
            return None;
        }
        if u == &session.username {
            http::respond(stream, 400, &format!(r#"{{"error":"{self_text}"}}"#));
            return None;
        }
    }
    Some((ids, usernames))
}

/// The oracle's `fetchUserID`: resolve usernames to ids; unknown usernames
/// drop out of the result.
fn resolve_usernames(server: &Server, usernames: &[String]) -> Vec<String> {
    let accounts = server.auth.list_users();
    usernames
        .iter()
        .filter_map(|u| accounts.iter().find(|a| a.username == *u).map(|a| a.user_id.clone()))
        .collect()
}

/// Persist the oracle's friend notifications through the notification store
/// (the persistence half of the oracle's `NotificationSend` fan-out).
fn deliver_friend_notifications(
    server: &Server,
    session: &Session,
    pending: &[nakama_core::PendingFriendNotification],
    now: i64,
) {
    let content = json!({"username": session.username}).to_string();
    for p in pending {
        server.notifications.send(
            std::slice::from_ref(&p.to),
            &p.subject,
            &content,
            p.code,
            &session.user_id,
            now,
        );
    }
}

/// `AddFriends`.
fn add(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let Some((ids, usernames)) = parse_targets(stream, &body, session, "Cannot add self as friend.") else { return };
    // An empty id+username list short-circuits before the core.
    if ids.is_empty() && usernames.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let mut all_ids = ids;
    all_ids.extend(resolve_usernames(server, &usernames));
    if all_ids.is_empty() {
        http::respond(stream, 400, r#"{"error":"No valid ID or username was provided."}"#);
        return;
    }
    let metadata = body.get("metadata").and_then(|v| v.as_str()).unwrap_or("");
    let metadata = if metadata.is_empty() { "{}" } else { metadata };
    let now = now_secs();
    let pending = server.friends.add(
        &session.user_id,
        &all_ids,
        metadata,
        &session.username,
        now,
        &|id| server.auth.get_user(id).is_ok(),
    );
    deliver_friend_notifications(server, session, &pending, now);
    http::respond(stream, 200, "{}");
}

/// `DeleteFriends` — note the oracle returns success (not the add/block
/// route's 400) when nothing resolves.
fn delete(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let Some((ids, usernames)) = parse_targets(stream, &body, session, "Cannot delete self.") else { return };
    if ids.is_empty() && usernames.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let mut all_ids = ids;
    all_ids.extend(resolve_usernames(server, &usernames));
    if all_ids.is_empty() {
        // The oracle logs "No valid ID or username was provided." and returns
        // an empty success here.
        http::respond(stream, 200, "{}");
        return;
    }
    let now = now_secs();
    let pending = server.friends.delete(&session.user_id, &all_ids, &session.username);
    deliver_friend_notifications(server, session, &pending, now);
    http::respond(stream, 200, "{}");
}

/// `BlockFriends`.
fn block(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let Some((ids, usernames)) = parse_targets(stream, &body, session, "Cannot block self.") else { return };
    if ids.is_empty() && usernames.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let mut all_ids = ids;
    all_ids.extend(resolve_usernames(server, &usernames));
    if all_ids.is_empty() {
        http::respond(stream, 400, r#"{"error":"No valid ID or username was provided."}"#);
        return;
    }
    let now = now_secs();
    server.friends.block(&session.user_id, &all_ids, now, &|id| server.auth.get_user(id).is_ok());
    http::respond(stream, 200, "{}");
}

/// `ImportFacebookFriends` — the gateway binds the whole body to `account`.
fn facebook_import(stream: &mut TcpStream, req: &Request) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let token = body.get("token").and_then(|v| v.as_str()).unwrap_or("");
    if token.is_empty() {
        http::respond(stream, 400, r#"{"error":"Facebook token is required."}"#);
        return;
    }
    // The house has no Facebook Graph access; a token can never authenticate.
    // This is the oracle's failure mode for an unauthenticated profile call.
    http::respond(stream, 401, r#"{"error":"Could not authenticate Facebook profile."}"#);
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
    fn friend_surface_requires_session() {
        let (_s, port) = booted();
        for (method, path) in [
            ("GET", "/v2/friend"),
            ("GET", "/v2/friend/friends"),
            ("POST", "/v2/friend"),
            ("POST", "/v2/friend/block"),
            ("DELETE", "/v2/friend"),
            ("POST", "/v2/friend/steam"),
            ("POST", "/v2/friend/facebook"),
        ] {
            let (status, _) = send(port, method, path, None, &json!({}));
            assert_eq!(status, 401, "{method} {path}");
        }
    }

    #[test]
    fn add_list_accept_delete_flow() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        // alice adds bob: a pending request, bob gets the request notice.
        let (status, _) = send(port, "POST", "/v2/friend", Some(&alice), &json!({"ids": ["steam-user-2"]}));
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", "/v2/friend", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        let friends = body.get("friends").and_then(|v| v.as_array()).unwrap();
        assert_eq!(friends.len(), 1);
        assert_eq!(friends[0].get("state").and_then(|v| v.as_i64()), Some(2));
        assert_eq!(friends[0].get("user").and_then(|u| u.get("id")).and_then(|v| v.as_str()), Some("steam-user-1"));
        assert_eq!(friends[0].get("user").and_then(|u| u.get("username")).and_then(|v| v.as_str()), Some("alice"));
        let (status, body) = send(port, "GET", "/v2/notification", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        let notes = body.get("notifications").and_then(|v| v.as_array()).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].get("code").and_then(|v| v.as_i64()), Some(-2));
        assert_eq!(notes[0].get("subject").and_then(|v| v.as_str()), Some("alice wants to add you as a friend"));
        assert_eq!(notes[0].get("sender_id").and_then(|v| v.as_str()), Some("steam-user-1"));
        // bob accepts: both edges flip to state 0, alice gets the accept notice.
        let (status, _) = send(port, "POST", "/v2/friend", Some(&bob), &json!({"ids": ["steam-user-1"]}));
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", "/v2/friend", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let friends = body.get("friends").and_then(|v| v.as_array()).unwrap();
        assert_eq!(friends[0].get("state").and_then(|v| v.as_i64()), Some(0));
        let (status, body) = send(port, "GET", "/v2/notification", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let notes = body.get("notifications").and_then(|v| v.as_array()).unwrap();
        assert_eq!(notes[0].get("code").and_then(|v| v.as_i64()), Some(-3));
        // The subject carries the accepter's (bob's) username; it lands in
        // alice's mailbox.
        assert_eq!(notes[0].get("subject").and_then(|v| v.as_str()), Some("bob accepted your friend request"));
        assert_eq!(notes[0].get("sender_id").and_then(|v| v.as_str()), Some("steam-user-2"));
        // alice deletes bob: both edges go, bob gets the removal notice.
        let (status, _) = send(port, "POST", "/v2/friend/block", Some(&alice), &json!({"ids": []}));
        assert_eq!(status, 200); // empty short-circuit
        let (status, _) = send(port, "DELETE", "/v2/friend", Some(&alice), &json!({"ids": ["steam-user-2"]}));
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", "/v2/friend", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert!(body.get("friends").and_then(|v| v.as_array()).unwrap().is_empty());
        let (status, body) = send(port, "GET", "/v2/notification?limit=10", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        let notes = body.get("notifications").and_then(|v| v.as_array()).unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].get("code").and_then(|v| v.as_i64()), Some(-9));
        assert_eq!(notes[1].get("subject").and_then(|v| v.as_str()), Some("alice removed you as a friend"));
    }

    #[test]
    fn self_and_validation_gates() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let (status, body) = send(port, "POST", "/v2/friend", Some(&alice), &json!({"ids": ["steam-user-1"]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Cannot add self as friend."));
        let (status, body) = send(port, "POST", "/v2/friend", Some(&alice), &json!({"usernames": [""]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Username must not be empty."));
        let (status, body) = send(port, "POST", "/v2/friend", Some(&alice), &json!({"usernames": ["alice"]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Cannot add self as friend."));
        let (status, body) = send(port, "POST", "/v2/friend", Some(&alice), &json!({"usernames": ["nobody"]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("No valid ID or username was provided."));
        let (status, body) = send(port, "DELETE", "/v2/friend", Some(&alice), &json!({"ids": ["steam-user-1"]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Cannot delete self."));
        // Delete with an unresolvable username returns success (the oracle's
        // log-and-return-empty path), unlike the add/block routes.
        let (status, _) = send(port, "DELETE", "/v2/friend", Some(&alice), &json!({"usernames": ["nobody"]}));
        assert_eq!(status, 200);
        let (status, body) = send(port, "POST", "/v2/friend/block", Some(&alice), &json!({"ids": ["steam-user-1"]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Cannot block self."));
        let (status, body) = send(port, "POST", "/v2/friend/block", Some(&alice), &json!({"usernames": ["nobody"]}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("No valid ID or username was provided."));
        // The social import routes: unconfigured steam, token-gated facebook.
        let (status, body) = send(port, "POST", "/v2/friend/steam", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Steam authentication is not configured."));
        let (status, body) = send(port, "POST", "/v2/friend/facebook", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Facebook token is required."));
        let (status, body) = send(port, "POST", "/v2/friend/facebook", Some(&alice), &json!({"token": "x"}));
        assert_eq!(status, 401);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Could not authenticate Facebook profile."));
    }

    #[test]
    fn block_fof_and_limit_gates() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        let carol = session_for(port, "user-3", "carol");
        // alice—bob and bob—carol friends.
        send(port, "POST", "/v2/friend", Some(&alice), &json!({"ids": ["steam-user-2"]}));
        send(port, "POST", "/v2/friend", Some(&bob), &json!({"ids": ["steam-user-1"]}));
        send(port, "POST", "/v2/friend", Some(&bob), &json!({"ids": ["steam-user-3"]}));
        send(port, "POST", "/v2/friend", Some(&carol), &json!({"ids": ["steam-user-2"]}));
        // alice's friend-of-friend: carol, via bob.
        let (status, body) = send(port, "GET", "/v2/friend/friends", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let fof = body.get("friends_of_friends").and_then(|v| v.as_array()).unwrap();
        assert_eq!(fof.len(), 1);
        assert_eq!(fof[0].get("referrer").and_then(|v| v.as_str()), Some("steam-user-2"));
        assert_eq!(fof[0].get("user").and_then(|u| u.get("username")).and_then(|v| v.as_str()), Some("carol"));
        // Limit + state guards.
        let (status, body) = send(port, "GET", "/v2/friend?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid limit - limit must be between 1 and 1000."));
        let (status, _) = send(port, "GET", "/v2/friend?limit=1001", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        let (status, body) = send(port, "GET", "/v2/friend?state=4", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid state - state must be between 0 and 3."));
        let (status, body) = send(port, "GET", "/v2/friend/friends?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid limit - limit must be between 1 and 100."));
        // Malformed cursor is invalid.
        let (status, body) = send(port, "GET", "/v2/friend?cursor=%21%21%21", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Cursor is invalid."));
        // alice blocks bob: alice's edge goes to state 3, bob's reverse edge
        // is dropped.
        let (status, _) = send(port, "POST", "/v2/friend/block", Some(&alice), &json!({"ids": ["steam-user-2"]}));
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", "/v2/friend?state=3", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let friends = body.get("friends").and_then(|v| v.as_array()).unwrap();
        assert_eq!(friends.len(), 1);
        assert_eq!(friends[0].get("state").and_then(|v| v.as_i64()), Some(3));
        let (status, body) = send(port, "GET", "/v2/friend", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        let friends = body.get("friends").and_then(|v| v.as_array()).unwrap();
        assert_eq!(friends.len(), 1); // carol only; the alice edge was dropped
        assert_eq!(friends[0].get("user").and_then(|u| u.get("id")).and_then(|v| v.as_str()), Some("steam-user-3"));
        // After the block, alice's FoF no longer includes carol via bob.
        let (status, body) = send(port, "GET", "/v2/friend/friends", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert!(body.get("friends_of_friends").and_then(|v| v.as_array()).unwrap().is_empty());
        // bob (blocked) cannot re-add alice.
        let (status, _) = send(port, "POST", "/v2/friend", Some(&bob), &json!({"ids": ["steam-user-1"]}));
        assert_eq!(status, 200); // accepted silently, nothing created
        let (_status, body) = send(port, "GET", "/v2/friend", Some(&bob), &json!({}));
        let friends = body.get("friends").and_then(|v| v.as_array()).unwrap();
        assert_eq!(friends.len(), 1); // still carol only
    }
}