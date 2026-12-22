//! The native session surface — the port of the oracle's `api_session.go`
//! handlers at their grpc-gateway paths:
//!
//! - `POST /v2/account/session/refresh` — `SessionRefresh` (`{token, vars}`
//!   body, where `token` carries the REFRESH token). This is the one session
//!   route the interceptor whitelists: it needs no user session because the
//!   refresh token authenticates it.
//! - `POST /v2/session/logout` — `SessionLogout` (`{token, refresh_token}`
//!   body), session-gated like the oracle's other API methods.
//!
//! Note the asymmetric paths (from the pb.gw.go mux): refresh lives under
//! `/v2/account/` — so the client authenticate catch-all is single-segment-only
//! and lets it fall through — while logout lives under `/v2/session/`.
//!
//! The oracle runs, for refresh: the `BeforeSessionRefresh` hook (may reject, or
//! return nil → NotFound "resource disabled"), the empty-refresh-token guard
//! (InvalidArgument "Refresh token is required."), the `SessionRefresh` core
//! (parse + validate the refresh token → Unauthenticated "Refresh token invalid
//! or expired."; look up the account → NotFound "User account not found."),
//! then reissues a fresh token + refresh token and returns the session
//! (`created = false`); the `AfterSessionRefresh` hook observes. For logout: the
//! `BeforeSessionLogout` hook, then the `SessionLogout` core (a session token
//! that is unknown or foreign → InvalidArgument "Session token invalid.";
//! likewise a refresh token → "Refresh token invalid."; both empty → drop every
//! session the user holds), then the `AfterSessionLogout` hook, then an empty
//! 200.
//!
//! Documented divergences from the oracle:
//! - the house's tokens are opaque self-contained strings, not expiring JWTs,
//!   and there is no separate refresh-token cache: a refresh resolves the
//!   session whose derived refresh token matches, then mints a fresh token and
//!   drops the old (the oracle re-signs the same token id);
//! - the house's auth store tracks no `disable_time` column, so the oracle's
//!   disabled-account ("User account banned.") branch cannot fire;
//! - the request `vars` map is accepted but inert — the house's session model
//!   stores no per-session vars;
//! - the refresh response is the house's full `Session` record (token /
//!   refresh_token / created / user_id / username), as the authenticate route
//!   already returns, rather than the oracle's token/refresh_token/created-only
//!   session;
//! - the before/after hooks are the house runtime's hook-bus subscribers
//!   (`Hook::BeforeSessionRefresh` etc.) rather than the oracle's single
//!   last-registered function.

use std::net::TcpStream;

use serde_json::{json, Value};

use nakama_runtime::{CallContext, Hook};

use crate::http::{self, Request};
use crate::Server;

/// The grpc-gateway v2 `HTTPStatusFromCode` mapping, used for before-hook
/// rejections (the hook's gRPC code becomes the HTTP status). Matches the
/// mapping the rest of the house surfaces rely on: InvalidArgument → 400,
/// NotFound → 404, PermissionDenied → 403, Unauthenticated → 401,
/// AlreadyExists → 409, Internal → 500, Unavailable → 503, FailedPrecondition →
/// 400 (deliberately not 412), OutOfRange → 400, Unimplemented → 501.
fn status_from_code(code: i32) -> u16 {
    match code {
        3 => 400,  // InvalidArgument
        5 => 404,  // NotFound
        6 => 409,  // AlreadyExists
        7 => 403,  // PermissionDenied
        9 => 400,  // FailedPrecondition
        11 => 400, // OutOfRange
        12 => 501, // Unimplemented
        13 => 500, // Internal
        14 => 503, // Unavailable
        16 => 401, // Unauthenticated
        _ => 500,  // Internal (gateway default)
    }
}

/// Handle a request whose path is a session route; returns true when the path
/// was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/v2/account/session/refresh") => refresh(stream, server, req),
        ("POST", "/v2/session/logout") => logout(stream, server, req),
        _ => return false,
    }
    true
}

/// `SessionRefresh`: whitelisted (no user session). Runs the before hook with an
/// empty user context (the oracle passes "" for the user id), guards the empty
/// refresh token, reissues via the auth store, then observes with the after hook.
fn refresh(stream: &mut TcpStream, server: &Server, req: &Request) {
    // The oracle's BeforeSessionRefresh sees an empty user id here (the caller
    // is not yet authenticated); an empty CallContext mirrors that.
    let ctx = CallContext::default();
    let mut body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);

    // BeforeSessionRefresh hook: reject on the first Err, treat an Ok(null) as
    // the oracle's "resource disabled" nil result, and let any Ok(...) replace
    // the request body.
    for result in server.runtime.emit_hook(Hook::BeforeSessionRefresh, &ctx, body.clone()) {
        match result {
            Err(e) => {
                http::respond(
                    stream,
                    status_from_code(e.code),
                    &json!({"error": e.message, "code": e.code}).to_string(),
                );
                return;
            }
            Ok(Value::Null) => {
                http::respond(stream, 404, r#"{"error":"Requested resource was not found."}"#);
                return;
            }
            Ok(v) => body = v,
        }
    }

    let token = body.get("token").and_then(|v| v.as_str()).unwrap_or("");
    if token.is_empty() {
        http::respond(stream, 400, r#"{"error":"Refresh token is required."}"#);
        return;
    }

    let session = match server.auth.refresh(token) {
        Ok(s) => s,
        Err(e) => {
            // Map the auth error to the oracle's status/message.
            let (status, msg) = match e {
                nakama_auth::AuthError::SessionNotFound => (401, "Refresh token invalid or expired."),
                nakama_auth::AuthError::AccountNotFound => (404, "User account not found."),
                _ => (500, "Error finding user account."),
            };
            http::respond(stream, status, &json!({"error": msg}).to_string());
            return;
        }
    };

    // AfterSessionRefresh hook: observation only, its results are discarded.
    server.runtime
        .emit_hook(Hook::AfterSessionRefresh, &ctx, serde_json::to_value(&session).unwrap_or(Value::Null));

    http::respond(stream, 200, &serde_json::to_string(&session).unwrap_or_default());
}

/// `SessionLogout`: session-gated. Runs the before hook, drops the presented
/// session(s) via the auth store, then observes with the after hook.
fn logout(stream: &mut TcpStream, server: &Server, req: &Request) {
    // The oracle's SessionLogout runs behind the session interceptor's default
    // branch; mirror the gate: no token or an unknown one is a 401.
    let token = http::query_param(&req.query, "token")
        .map(|s| s.to_string())
        .or_else(|| {
            http::header(&req.headers, "authorization")
                .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
        });
    let session = token.as_deref().and_then(|tok| server.auth.session(tok).ok());
    let Some(session) = session else {
        http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
        return;
    };
    let ctx = CallContext {
        user_id: session.user_id.clone(),
        username: session.username.clone(),
        session_id: token.clone().unwrap_or_default(),
        ..Default::default()
    };
    let mut body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);

    // BeforeSessionLogout hook: reject on the first Err, Ok(null) is disabled,
    // Ok(...) replaces the request body.
    for result in server.runtime.emit_hook(Hook::BeforeSessionLogout, &ctx, body.clone()) {
        match result {
            Err(e) => {
                http::respond(
                    stream,
                    status_from_code(e.code),
                    &json!({"error": e.message, "code": e.code}).to_string(),
                );
                return;
            }
            Ok(Value::Null) => {
                http::respond(stream, 404, r#"{"error":"Requested resource was not found."}"#);
                return;
            }
            Ok(v) => body = v,
        }
    }

    let sess_token = body.get("token").and_then(|v| v.as_str()).unwrap_or("");
    let refresh_token = body.get("refresh_token").and_then(|v| v.as_str()).unwrap_or("");

    if let Err(e) = server.auth.logout_session(&session.user_id, sess_token, refresh_token) {
        let (status, msg) = match e {
            nakama_auth::AuthError::SessionTokenInvalid => (400, "Session token invalid."),
            nakama_auth::AuthError::RefreshTokenInvalid => (400, "Refresh token invalid."),
            _ => (500, "Error processing session logout."),
        };
        http::respond(stream, status, &json!({"error": msg}).to_string());
        return;
    }

    // AfterSessionLogout hook: observation only, its results are discarded.
    server.runtime.emit_hook(Hook::AfterSessionLogout, &ctx, body);

    http::respond(stream, 200, "{}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http::spawn;
    use nakama_runtime::RpcError;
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

    fn session_for(port: u16, id: &str, username: &str) -> (String, String) {
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/steam",
            None,
            &json!({"id": id, "username": username}),
        );
        assert_eq!(status, 200);
        (
            body.get("token").and_then(|v| v.as_str()).unwrap().to_string(),
            body.get("refresh_token").and_then(|v| v.as_str()).unwrap().to_string(),
        )
    }

    #[test]
    fn refresh_routes_and_gates() {
        let (_s, port) = booted();
        // An empty refresh token is the oracle's InvalidArgument guard.
        let (status, body) = send(port, "POST", "/v2/account/session/refresh", None, &json!({"token": ""}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Refresh token is required.")
        );
        // An unknown refresh token is Unauthenticated.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/session/refresh",
            None,
            &json!({"token": "nope.refresh"}),
        );
        assert_eq!(status, 401);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Refresh token invalid or expired.")
        );
        // Non-POST on the refresh path is not the route (falls through to 404).
        let (status, _) = send(port, "GET", "/v2/account/session/refresh", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn refresh_reissues_and_old_token_dies() {
        let (_s, port) = booted();
        let (token, refresh) = session_for(port, "user-1", "alice");
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/session/refresh",
            None,
            &json!({"token": refresh}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("created").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(body.get("user_id").and_then(|v| v.as_str()), Some("steam-user-1"));
        let new_token = body.get("token").and_then(|v| v.as_str()).unwrap().to_string();
        assert_ne!(new_token, token);
        // The new token authenticates; the old one is gone.
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-1", Some(&new_token), &json!({}));
        assert_eq!(status, 200);
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-1", Some(&token), &json!({}));
        assert_eq!(status, 401);
    }

    #[test]
    fn logout_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "POST", "/v2/session/logout", None, &json!({"token": "", "refresh_token": ""}));
        assert_eq!(status, 401);
        // Non-POST falls through.
        let (status, _) = send(port, "GET", "/v2/session/logout", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn logout_drops_presented_and_all_sessions() {
        let (_s, port) = booted();
        let (token, _refresh) = session_for(port, "user-1", "alice");
        // Logout by the session token.
        let (status, body) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&token),
            &json!({"token": token, "refresh_token": ""}),
        );
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
        // The session is gone (a request with it is now unauthorized).
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-1", Some(&token), &json!({}));
        assert_eq!(status, 401);
        // A fresh session, logged out by its refresh token with no session gate
        // token mismatch: present the refresh token while authenticated.
        let (token2, refresh2) = session_for(port, "user-2", "bob");
        let (status, _) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&token2),
            &json!({"token": "", "refresh_token": refresh2}),
        );
        assert_eq!(status, 200);
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-2", Some(&token2), &json!({}));
        assert_eq!(status, 401);
        // Empty token+refresh drops ALL of the caller's sessions.
        let (token3, _) = session_for(port, "user-3", "carol");
        let (status, _) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&token3),
            &json!({"token": "", "refresh_token": ""}),
        );
        assert_eq!(status, 200);
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-3", Some(&token3), &json!({}));
        assert_eq!(status, 401);
    }

    #[test]
    fn logout_rejects_foreign_token() {
        let (_s, port) = booted();
        let (alice_token, _) = session_for(port, "user-1", "alice");
        let (_bob_token, bob_refresh) = session_for(port, "user-2", "bob");
        // Alice presents Bob's refresh token → RefreshTokenInvalid (400).
        let (status, body) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&alice_token),
            &json!({"token": "", "refresh_token": bob_refresh}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Refresh token invalid.")
        );
        // Alice presents an unknown session token → SessionTokenInvalid (400).
        let (status, body) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&alice_token),
            &json!({"token": "nope", "refresh_token": ""}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Session token invalid.")
        );
        // Alice's own session survives.
        let (status, _) = send(port, "GET", "/v2/user?ids=steam-user-1", Some(&alice_token), &json!({}));
        assert_eq!(status, 200);
    }

    #[test]
    fn session_before_hook_can_reject() {
        let (server, port) = booted();
        let (_token, refresh) = session_for(port, "user-1", "alice");
        // A rejection hook (PermissionDenied) → 403 with the hook's code.
        server.runtime.register_hook(
            Hook::BeforeSessionRefresh,
            Arc::new(|_ctx, _p| Err(RpcError { message: "blocked by hook".into(), code: 7 })),
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/session/refresh",
            None,
            &json!({"token": refresh}),
        );
        assert_eq!(status, 403);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("blocked by hook"));
        assert_eq!(body.get("code").and_then(|v| v.as_i64()), Some(7));
    }

    #[test]
    fn session_before_hook_null_result_is_disabled() {
        let (server, port) = booted();
        let (token, _refresh) = session_for(port, "user-1", "alice");
        // An Ok(null) result is the oracle's "resource disabled" nil → 404.
        server.runtime.register_hook(
            Hook::BeforeSessionLogout,
            Arc::new(|_ctx, _p| Ok(Value::Null)),
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&token),
            &json!({"token": "", "refresh_token": ""}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Requested resource was not found.")
        );
    }

    #[test]
    fn logout_before_hook_can_reject() {
        let (server, port) = booted();
        let (token, _refresh) = session_for(port, "user-1", "alice");
        server.runtime.register_hook(
            Hook::BeforeSessionLogout,
            Arc::new(|_ctx, _p| Err(RpcError { message: "logout blocked".into(), code: 3 })),
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/session/logout",
            Some(&token),
            &json!({"token": token, "refresh_token": ""}),
        );
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("logout blocked"));
    }
}