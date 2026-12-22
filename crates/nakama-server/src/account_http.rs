//! The native account surface — the port of the oracle's canonical account
//! routes (`api_account.go` + `api_authenticate.go` + the `Account` CRUD in
//! `api.proto`), which is the path the game client actually walks at the menu
//! (RE assessment line 660): `POST /v2/account/authenticate/steam?create=true&
//! username=<steamid>`, then `GET /v2/account`.
//!
//! Routes served here (all under the session interceptor's rules):
//! - `POST /v2/account/authenticate` — the generic runtime-registry provider.
//! - `POST /v2/account/authenticate/{custom,device,email,steam}` — the
//!   provider-specific cores, each with the oracle's API-layer validation
//!   (exact messages) then its core (`authenticate_with_create` et al).
//! - `POST /v2/account/authenticate/{apple,facebook,facebookinstantgame,
//!   gamecenter,google}` — the external providers the house cannot verify
//!   offline; they answer the oracle's Apple not-configured precondition.
//! - `GET /v2/account` — GetAccount (session-gated).
//! - `PUT /v2/account` — UpdateAccount (session-gated, `body: "*"`).
//! - `DELETE /v2/account` — DeleteAccount (session-gated).
//!
//! The authenticate routes are NOT session-gated (they mint the session); the
//! CRUD routes run behind the interceptor's default branch (no/unknown token →
//! 401). The `create` query param is a BoolValue with default TRUE
//! (`?create=false` disables registration); an unparseable value falls back to
//! the default (the house's bool-query convention) rather than the gateway's
//! parse 400.
//!
//! The flat `POST /v2/account/{provider}` convention (the house's pre-existing
//! dev route) is untouched and coexists: this surface adds the canonical
//! `/v2/account/authenticate/...` paths alongside it. The catch-all in `http.rs`
//! excludes the `authenticate` segment so the canonical routes reach here.
//!
//! Documented divergences from the oracle:
//! - the generic authenticate route always answers NotFound "Authentication
//!   provider not found: {lowered}" — the house registers no runtime auth
//!   providers, so every registry lookup misses (the oracle's own NotFound);
//! - the five external providers short-circuit to the not-configured
//!   precondition regardless of token: offline verification can never succeed,
//!   and the oracle's per-provider token checks only fire for a configured
//!   provider, so the precondition is the terminal honest answer;
//! - the canonical steam route, when the house runs unconfigured (offline),
//!   trusts the identity the client presents — the RE-observed wire carries the
//!   steam id as the query `username`, and the house's dev convention also
//!   allows a plain `id` in the body; with neither, it answers the oracle's
//!   not-configured precondition;
//! - GetAccount's `user` object is the house's slim record (id/username/
//!   display_name/avatar_url/lang_tag/location/timezone/steam_id/online), not
//!   the oracle's full `User` (the house holds no metadata, edge_count, or
//!   create/update times); `wallet` is the house's wallet vector serialized as
//!   a JSON string (empty vector → "", matching the oracle's NULL → "");
//!   `providers` carries only the steam identity (the house's device rows are
//!   provider-less, so no provider-tagged identities exist);
//! - the house holds no disable column, so the oracle's "User account banned."
//!   PermissionDenied checks in the email/username/steam cores have no house
//!   counterpart;
//! - password verification is the house's salted SHA-256 (`verify_password`),
//!   the stand-in for the oracle's bcrypt.

use std::net::TcpStream;

use nakama_auth::{AuthError, Provider};
use nakama_protocol::{AccountUpdateOp, Session};
use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

/// The grpc-gateway v2 `HTTPStatusFromCode` mapping (the house's shared
/// mapping, a private copy per surface file): InvalidArgument → 400, NotFound →
/// 404, PermissionDenied → 403, Unauthenticated → 401, AlreadyExists → 409,
/// Internal → 500, Unavailable → 503, FailedPrecondition → 400, OutOfRange →
/// 400, Unimplemented → 501.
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
        _ => 500,
    }
}

/// The oracle's `invalidUsernameRegex` (`([[:cntrl:]]|[[\t\n\r\f\v]])+`): C0/DEL
/// controls only. The wire message says "no spaces or control characters" but
/// the regex does not match spaces — an oracle quirk the house mirrors verbatim
/// (the house's `update_account` username check uses the same control-only
/// rule). Distinct from `has_invalid_chars` below, which is the oracle's
/// `invalidCharsRegex` (control + whitespace).
fn has_control_chars(s: &str) -> bool {
    s.chars().any(|c| {
        let n = c as u32;
        n <= 0x1F || n == 0x7F
    })
}

/// The oracle's `invalidCharsRegex` (`([[:cntrl:]]|[[:space:]])+`): C0/DEL
/// controls plus the ASCII whitespace set (space and tab are the only members
/// above 0x1F). Mirrors nakama-auth's private `has_invalid_chars`.
fn has_invalid_chars(s: &str) -> bool {
    s.chars().any(|c| {
        let n = c as u32;
        n <= 0x1F || n == 0x7F || c == ' ' || c == '\t'
    })
}

/// The oracle's `emailRegex` (`^.+@.+\..+$`): a non-empty local part, then a
/// domain containing a dot with at least one character on either side of it.
/// Mirrors nakama-auth's private `valid_email_format`.
fn valid_email_format(email: &str) -> bool {
    match email.find('@') {
        Some(at) if at > 0 => match email[at + 1..].find('.') {
            Some(dot) => dot > 0 && dot + 1 < email.len() - at - 1,
            None => false,
        },
        _ => false,
    }
}

/// The shared `username` query guard (every authenticate route): empty → None
/// (the route generates one); a control character or over 128 bytes → the
/// oracle's InvalidArgument 400 (the caller emits the status + message).
fn validate_username(raw: &str) -> Result<Option<String>, (u16, &'static str)> {
    if raw.is_empty() {
        return Ok(None);
    }
    if has_control_chars(raw) {
        return Err((400, "Username invalid, no spaces or control characters allowed."));
    }
    if raw.len() > 128 {
        return Err((400, "Username invalid, must be 1-128 bytes."));
    }
    Ok(Some(raw.to_string()))
}

/// The `create` query param (BoolValue, default true): `?create=false` → false;
/// anything else (including absent or unparseable) → true.
fn query_create(query: &str) -> bool {
    http::query_param(query, "create").map(|v| v == "true").unwrap_or(true)
}

/// Parse the request body; a missing/empty/malformed body is JSON null (the
/// house's lenient convention, matching the flat authenticate route).
fn json_body(req: &Request) -> Value {
    serde_json::from_slice(&req.body).unwrap_or(Value::Null)
}

fn reject(stream: &mut TcpStream, code: u16, msg: &str) {
    http::respond(stream, code, &json!({"error": msg}).to_string());
}

fn respond_session(stream: &mut TcpStream, session: &Session) {
    http::respond(stream, 200, &serde_json::to_string(session).unwrap_or_default());
}

/// Map an auth-core rejection to the oracle's status + verbatim message. The
/// cores return gRPC statuses directly (`AuthRejected(code, msg)`), so the code
/// maps to a status and the message is emitted unchanged.
fn auth_error(stream: &mut TcpStream, e: AuthError) {
    match &e {
        AuthError::AuthRejected(code, msg) => {
            let status = status_from_code(*code as i32);
            reject(stream, status, msg);
        }
        // The oracle's steam core on ticket failure: Unauthenticated.
        AuthError::SteamVerification(_) => {
            reject(stream, 401, "Could not authenticate Steam profile.");
        }
        AuthError::SteamNotConfigured => {
            reject(stream, 400, "Steam authentication is not configured.");
        }
        AuthError::AccountNotFound => {
            reject(stream, 404, "Account not found.");
        }
        AuthError::InvalidUsername => {
            reject(stream, 400, "Username invalid, no spaces or control characters allowed.");
        }
        _ => reject(stream, 400, &e.to_string()),
    }
}

/// The session interceptor's default branch: no token or an unknown one is a
/// 401. Returns the live session on success.
fn session_gate(req: &Request, server: &Server, stream: &mut TcpStream) -> Option<Session> {
    let token = http::query_param(&req.query, "token")
        .map(|s| s.to_string())
        .or_else(|| {
            http::header(&req.headers, "authorization")
                .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
        });
    match token.as_deref().and_then(|tok| server.auth.session(tok).ok()) {
        Some(s) => Some(s),
        None => {
            http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
            None
        }
    }
}

/// Handle a request on the canonical account surface; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // POST /v2/account/authenticate[/{provider}]
    if req.method == "POST" {
        if let Some(rest) = req.path.strip_prefix("/v2/account/authenticate") {
            let provider = if rest.is_empty() {
                None
            } else if let Some(p) = rest.strip_prefix('/') {
                if p.contains('/') {
                    return false;
                }
                Some(p)
            } else {
                return false;
            };
            return authenticate(req, server, stream, provider);
        }
    }
    // GET/PUT/DELETE /v2/account (exact)
    if req.path == "/v2/account" {
        match req.method.as_str() {
            "GET" => return get_account(req, server, stream),
            "PUT" => return update_account(req, server, stream),
            "DELETE" => return delete_account(req, server, stream),
            _ => return false,
        }
    }
    false
}

fn authenticate(
    req: &Request,
    server: &Server,
    stream: &mut TcpStream,
    provider: Option<&str>,
) -> bool {
    match provider {
        None => authenticate_generic(req, server, stream),
        Some("custom") => authenticate_custom(req, server, stream),
        Some("device") => authenticate_device(req, server, stream),
        Some("email") => authenticate_email(req, server, stream),
        Some("steam") => authenticate_steam(req, server, stream),
        Some("apple") => {
            reject(stream, 400, "Apple authentication is not configured.");
            true
        }
        Some("facebook") => {
            reject(stream, 400, "Facebook authentication is not configured.");
            true
        }
        Some("google") => {
            reject(stream, 400, "Google authentication is not configured.");
            true
        }
        Some("facebookinstantgame") => {
            reject(stream, 400, "Facebook Instant Game authentication is not configured.");
            true
        }
        Some("gamecenter") => {
            reject(stream, 400, "GameCenter authentication is not configured.");
            true
        }
        // The gateway registers only the providers above; an unregistered
        // canonical authenticate path falls through to the router's 404.
        Some(_) => false,
    }
}

/// The shared tail of every provider route: validate the `username` query param,
/// then run `core` (which issues the session or returns the core's rejection).
fn finish_authenticate(
    req: &Request,
    stream: &mut TcpStream,
    core: impl FnOnce(Option<String>, bool) -> Result<Session, AuthError>,
) {
    let username_raw = http::query_param(&req.query, "username").unwrap_or("");
    let username = match validate_username(username_raw) {
        Ok(u) => u,
        Err((code, msg)) => {
            reject(stream, code, msg);
            return;
        }
    };
    let create = query_create(&req.query);
    match core(username, create) {
        Ok(session) => respond_session(stream, &session),
        Err(e) => auth_error(stream, e),
    }
}

/// The generic route: the provider name comes from the body's `provider` field
/// (AccountProvider), lowercased by the oracle's core. The house registers no
/// runtime auth providers, so every lookup answers the oracle's NotFound.
fn authenticate_generic(req: &Request, _server: &Server, stream: &mut TcpStream) -> bool {
    let body = json_body(req);
    let provider = body.get("provider").and_then(|v| v.as_str()).unwrap_or("");
    if provider.is_empty() {
        reject(stream, 400, "Provider name is required.");
        return true;
    }
    // The username guard runs before the registry lookup (the oracle's order).
    let username_raw = http::query_param(&req.query, "username").unwrap_or("");
    if let Err((code, msg)) = validate_username(username_raw) {
        reject(stream, code, msg);
        return true;
    }
    let _ = query_create(&req.query);
    let lowered = provider.to_lowercase();
    reject(stream, 404, &format!("Authentication provider not found: {lowered}"));
    true
}

fn authenticate_custom(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let body = json_body(req);
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        reject(stream, 400, "Custom ID is required.");
        return true;
    }
    if has_invalid_chars(id) {
        reject(stream, 400, "Custom ID invalid, no spaces or control characters allowed.");
        return true;
    }
    if id.len() < 6 || id.len() > 128 {
        reject(stream, 400, "Custom ID invalid, must be 6-128 bytes.");
        return true;
    }
    finish_authenticate(req, stream, |username, create| {
        server
            .auth
            .authenticate_with_create(Provider::Custom, id, username.as_deref(), create)
    });
    true
}

fn authenticate_device(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let body = json_body(req);
    let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        reject(stream, 400, "Device ID is required.");
        return true;
    }
    if has_invalid_chars(id) {
        reject(stream, 400, "Device ID invalid, no spaces or control characters allowed.");
        return true;
    }
    if id.len() < 10 || id.len() > 128 {
        reject(stream, 400, "Device ID invalid, must be 10-128 bytes.");
        return true;
    }
    finish_authenticate(req, stream, |username, create| {
        server
            .auth
            .authenticate_with_create(Provider::Device, id, username.as_deref(), create)
    });
    true
}

fn authenticate_email(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let body = json_body(req);
    // A null/non-object body is the oracle's `in.Account == nil`: the account
    // sub-object was never supplied.
    if !body.is_object() {
        reject(stream, 400, "Email address and password is required.");
        return true;
    }
    let email = body.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    // The oracle's username-login path: a password with no email logs in by
    // username (creation is never possible there).
    let attempt_username_login = email.is_empty();
    if !attempt_username_login {
        if has_invalid_chars(email) {
            reject(stream, 400, "Invalid email address, no spaces or control characters allowed.");
            return true;
        }
        if !valid_email_format(email) {
            reject(stream, 400, "Invalid email address format.");
            return true;
        }
        if email.len() < 10 || email.len() > 255 {
            reject(stream, 400, "Invalid email address, must be 10-255 bytes.");
            return true;
        }
    }
    if password.len() < 8 {
        reject(stream, 400, "Password must be at least 8 characters long.");
        return true;
    }
    let username_raw = http::query_param(&req.query, "username").unwrap_or("");
    let username = if username_raw.is_empty() {
        if attempt_username_login {
            reject(stream, 400, "Username is required when email address is not supplied.");
            return true;
        }
        // Email supplied, username allowed to be generated downstream.
        None
    } else {
        match validate_username(username_raw) {
            Ok(u) => u,
            Err((code, msg)) => {
                reject(stream, code, msg);
                return true;
            }
        }
    };
    let create = query_create(&req.query);
    let result = if attempt_username_login {
        server.auth.authenticate_username(username_raw, password)
    } else {
        server
            .auth
            .authenticate_email(email, password, username.as_deref(), create)
    };
    match result {
        Ok(session) => respond_session(stream, &session),
        Err(e) => auth_error(stream, e),
    }
    true
}

fn authenticate_steam(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let body = json_body(req);
    let username_raw = http::query_param(&req.query, "username").unwrap_or("");
    let username = match validate_username(username_raw) {
        Ok(u) => u,
        Err((code, msg)) => {
            reject(stream, code, msg);
            return true;
        }
    };
    let create = query_create(&req.query);
    if server.auth.steam_configured() {
        // The oracle's order: token required, then ticket verification.
        let token = body.get("token").and_then(|v| v.as_str()).unwrap_or("");
        if token.is_empty() {
            reject(stream, 400, "Steam access token is required.");
            return true;
        }
        match server.auth.authenticate_steam_with_create(token, username.as_deref(), create) {
            Ok(session) => respond_session(stream, &session),
            Err(e) => auth_error(stream, e),
        }
        return true;
    }
    // Offline: the house trusts the identity the client presents. The RE-observed
    // wire carries the steam id as the query username; the house's dev convention
    // also allows a plain "id" in the body. With neither, there is nothing to
    // trust, so the oracle's not-configured precondition is the honest answer.
    let steam_id = body
        .get("id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| username.clone());
    match steam_id {
        Some(steam_id) => match server.auth.authenticate_with_create(
            Provider::Steam,
            &steam_id,
            username.as_deref(),
            create,
        ) {
            Ok(session) => respond_session(stream, &session),
            Err(e) => auth_error(stream, e),
        },
        None => reject(stream, 400, "Steam authentication is not configured."),
    }
    true
}

/// Tri-state mapping for a nullable StringValue column: absent/null → None
/// (leave the column alone); empty string → Some(None) (set NULL, the oracle's
/// empty-value semantics); non-empty → Some(Some(s)).
fn tri_state(v: Option<&Value>) -> Option<Option<String>> {
    let s = v?.as_str()?;
    Some(if s.is_empty() { None } else { Some(s.to_string()) })
}

fn get_account(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let Some(session) = session_gate(req, server, stream) else {
        return true;
    };
    match server.auth.get_user(&session.user_id) {
        Ok(acc) => {
            let devices: Vec<Value> = server
                .auth
                .user_devices(&session.user_id)
                .into_iter()
                .map(|id| json!({"id": id}))
                .collect();
            let providers = match &acc.steam_id {
                Some(sid) => vec![json!({"provider": "steam", "provider_user_id": sid})],
                None => vec![],
            };
            // Stand-in parity: the wallet rides as a JSON *string*, and an empty
            // wallet is "{}" — the client parses it, so "" is not a valid answer.
            let wallet = if acc.wallet.is_empty() {
                "{}".to_string()
            } else {
                serde_json::to_string(&acc.wallet).unwrap_or_default()
            };
            let metadata = if acc.metadata.is_null() {
                "{}".to_string()
            } else {
                acc.metadata.to_string()
            };
            http::respond(
                stream,
                200,
                &json!({
                    "user": {
                        "id": acc.user_id,
                        "username": acc.username,
                        "display_name": acc.display_name.clone().unwrap_or_default(),
                        "avatar_url": acc.avatar_url.clone().unwrap_or_default(),
                        "lang_tag": acc.lang_tag.clone().unwrap_or_default(),
                        "location": acc.location.clone().unwrap_or_default(),
                        "timezone": acc.timezone.clone().unwrap_or_default(),
                        "steam_id": acc.steam_id.clone().unwrap_or_default(),
                        "online": true,
                        "metadata": metadata,
                    },
                    "wallet": wallet,
                    "email": acc.email.clone().unwrap_or_default(),
                    "devices": devices,
                    "custom_id": acc.custom_id.clone().unwrap_or_default(),
                    "providers": providers,
                })
                .to_string(),
            );
        }
        Err(AuthError::AccountNotFound) => reject(stream, 404, "Account not found."),
        Err(_) => reject(stream, 500, "Error retrieving user account."),
    }
    true
}

fn update_account(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let Some(session) = session_gate(req, server, stream) else {
        return true;
    };
    let body = json_body(req);
    let mut op = AccountUpdateOp {
        user_id: session.user_id.clone(),
        ..Default::default()
    };
    // The oracle's username guard: a supplied (non-null) username must be
    // 1-128 bytes; absent/null leaves it alone. An empty-string username is the
    // guard's len < 1 case → 400.
    if let Some(v) = body.get("username") {
        if let Some(s) = v.as_str() {
            if s.is_empty() || s.len() > 128 {
                reject(stream, 400, "Username invalid, must be 1-128 bytes.");
                return true;
            }
            op.username = s.to_string();
        }
    }
    op.display_name = tri_state(body.get("display_name"));
    op.timezone = tri_state(body.get("timezone"));
    op.location = tri_state(body.get("location"));
    op.lang_tag = tri_state(body.get("lang_tag"));
    op.avatar_url = tri_state(body.get("avatar_url"));
    match server.auth.update_account(&op) {
        Ok(_) => http::respond(stream, 200, "{}"),
        Err(AuthError::AccountNotFound) => reject(stream, 404, "Account not found."),
        Err(AuthError::InvalidUsername) => {
            reject(stream, 400, "Username invalid, no spaces or control characters allowed.")
        }
        Err(_) => reject(stream, 500, "Error while trying to update account."),
    }
    true
}

fn delete_account(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let Some(session) = session_gate(req, server, stream) else {
        return true;
    };
    match server.auth.delete_user(&session.user_id) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(AuthError::AccountNotFound) => reject(stream, 404, "Account not found."),
        Err(_) => reject(stream, 500, "Error deleting user account."),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http::spawn;
    use serde_json::json;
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

    /// A session via the canonical custom route (the id must satisfy the
    /// oracle's 6-128 byte custom-ID rule).
    fn session_for(port: u16, id: &str, username: &str) -> String {
        let (status, body) = send(
            port,
            "POST",
            &format!("/v2/account/authenticate/custom?username={username}"),
            None,
            &json!({"id": id}),
        );
        assert_eq!(status, 200);
        body.get("token").and_then(|v| v.as_str()).unwrap().to_string()
    }

    #[test]
    fn custom_authenticate_creates_and_gates_get_account() {
        let (_s, port) = booted();
        // The canonical custom route creates the account and mints a session.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/custom?username=alice",
            None,
            &json!({"id": "alice01"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("created").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(body.get("user_id").and_then(|v| v.as_str()), Some("custom-alice01"));
        let token = body.get("token").and_then(|v| v.as_str()).unwrap().to_string();
        // Re-authenticating keeps the account (created=false).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/custom?username=alice",
            None,
            &json!({"id": "alice01"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("created").and_then(|v| v.as_bool()), Some(false));
        // GetAccount is session-gated: no token / unknown token is a 401.
        let (status, _) = send(port, "GET", "/v2/account", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "GET", "/v2/account", Some("bogus"), &json!({}));
        assert_eq!(status, 401);
        // With the session, the account comes back in the oracle's vocabulary.
        let (status, body) = send(port, "GET", "/v2/account", Some(&token), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.pointer("/user/id").and_then(|v| v.as_str()), Some("custom-alice01"));
        assert_eq!(body.pointer("/user/username").and_then(|v| v.as_str()), Some("alice"));
        assert_eq!(body.get("email").and_then(|v| v.as_str()), Some(""));
        assert_eq!(body.get("custom_id").and_then(|v| v.as_str()), Some(""));
        assert_eq!(body.get("wallet").and_then(|v| v.as_str()), Some("{}"));
        assert_eq!(body.get("devices").and_then(|v| v.as_array()).unwrap().len(), 0);
        // A custom identity is not a provider identity, so providers is empty.
        assert_eq!(body.get("providers").and_then(|v| v.as_array()).unwrap().len(), 0);
    }

    #[test]
    fn custom_authenticate_validation() {
        let (_s, port) = booted();
        // Missing id.
        let (status, body) = send(port, "POST", "/v2/account/authenticate/custom", None, &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Custom ID is required."));
        // Invalid characters (the oracle's invalidCharsRegex includes space).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/custom",
            None,
            &json!({"id": "bad id"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Custom ID invalid, no spaces or control characters allowed.")
        );
        // Too short (6-128 byte rule).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/custom",
            None,
            &json!({"id": "abc"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Custom ID invalid, must be 6-128 bytes.")
        );
        // An invalid username 400s even with a valid id (the oracle's order).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/custom?username=bad\u{1}name",
            None,
            &json!({"id": "valid01"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Username invalid, no spaces or control characters allowed.")
        );
    }

    #[test]
    fn device_authenticate_validation() {
        let (_s, port) = booted();
        let (status, body) = send(port, "POST", "/v2/account/authenticate/device", None, &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Device ID is required."));
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/device",
            None,
            &json!({"id": "short"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Device ID invalid, must be 10-128 bytes.")
        );
        // A valid device id registers the device row (visible via GetAccount).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/device",
            None,
            &json!({"id": "device-id-123456"}),
        );
        assert_eq!(status, 200);
        let token = body.get("token").and_then(|v| v.as_str()).unwrap().to_string();
        let (status, body) = send(port, "GET", "/v2/account", Some(&token), &json!({}));
        assert_eq!(status, 200);
        let devices = body.get("devices").and_then(|v| v.as_array()).unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].get("id").and_then(|v| v.as_str()), Some("device-id-123456"));
    }

    #[test]
    fn generic_authenticate_provider_guard_and_not_found() {
        let (_s, port) = booted();
        // No provider.
        let (status, body) = send(port, "POST", "/v2/account/authenticate", None, &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Provider name is required."));
        // A provider the house has no registry entry for is the oracle's
        // NotFound, with the provider name lowercased.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate",
            None,
            &json!({"provider": "Steam"}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Authentication provider not found: steam")
        );
    }

    #[test]
    fn steam_authenticate_offline_trusts_username() {
        let (_s, port) = booted();
        // The game's real menu wire: create=true + the steam id as the query
        // username, no ticket (the house runs unconfigured/offline).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/steam?create=true&username=76561198000000000",
            None,
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("created").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(body.get("user_id").and_then(|v| v.as_str()), Some("steam-76561198000000000"));
        let token = body.get("token").and_then(|v| v.as_str()).unwrap().to_string();
        // GetAccount carries the steam identity in both user.steam_id and providers.
        let (status, body) = send(port, "GET", "/v2/account", Some(&token), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(
            body.pointer("/user/steam_id").and_then(|v| v.as_str()),
            Some("76561198000000000")
        );
        let providers = body.get("providers").and_then(|v| v.as_array()).unwrap();
        assert_eq!(providers.len(), 1);
        assert_eq!(providers[0].get("provider").and_then(|v| v.as_str()), Some("steam"));
        assert_eq!(
            providers[0].get("provider_user_id").and_then(|v| v.as_str()),
            Some("76561198000000000")
        );
        // create=false against an unknown steam id is the oracle's NotFound.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/steam?create=false&username=76561199999999999",
            None,
            &json!({}),
        );
        assert_eq!(status, 404);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("User account not found."));
    }

    #[test]
    fn external_providers_answer_not_configured() {
        let (_s, port) = booted();
        for (provider, msg) in [
            ("apple", "Apple authentication is not configured."),
            ("facebook", "Facebook authentication is not configured."),
            ("google", "Google authentication is not configured."),
            ("facebookinstantgame", "Facebook Instant Game authentication is not configured."),
            ("gamecenter", "GameCenter authentication is not configured."),
        ] {
            let (status, body) = send(
                port,
                "POST",
                &format!("/v2/account/authenticate/{provider}"),
                None,
                &json!({"token": "x"}),
            );
            assert_eq!(status, 400, "{provider}");
            assert_eq!(body.get("error").and_then(|v| v.as_str()), Some(msg), "{provider}");
        }
        // An unregistered canonical authenticate path falls through to the 404.
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/authenticate/unknownprovider",
            None,
            &json!({}),
        );
        assert_eq!(status, 404);
    }

    #[test]
    fn email_authenticate_create_login_and_username_login() {
        let (_s, port) = booted();
        // Email + password creates the account (create defaults to true).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/email?username=zero",
            None,
            &json!({"email": "Zero@Example.com", "password": "password123"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("created").and_then(|v| v.as_bool()), Some(true));
        // A wrong password is the oracle's Unauthenticated.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/email?username=zero",
            None,
            &json!({"email": "zero@example.com", "password": "wrongpass1"}),
        );
        assert_eq!(status, 401);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid credentials."));
        // A password with no email is the username-login path.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/email?username=zero",
            None,
            &json!({"password": "password123"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("user_id").and_then(|v| v.as_str()), Some("email-zero@example.com"));
        // The username-login path never creates: an unknown username is NotFound.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/email?username=nobody",
            None,
            &json!({"password": "password123"}),
        );
        assert_eq!(status, 404);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("User account not found."));
        // Email validation: a short password and a malformed address 400.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/email",
            None,
            &json!({"email": "zero@example.com", "password": "short"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Password must be at least 8 characters long.")
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/authenticate/email",
            None,
            &json!({"email": "not-an-email", "password": "password123"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid email address format.")
        );
    }

    #[test]
    fn update_and_delete_account() {
        let (_s, port) = booted();
        let token = session_for(port, "alice01", "alice");
        // PUT updates the username and a nullable column; the body is the
        // UpdateAccountRequest itself (body: "*").
        let (status, body) = send(
            port,
            "PUT",
            "/v2/account",
            Some(&token),
            &json!({"username": "newname", "display_name": "New Name"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
        let (status, body) = send(port, "GET", "/v2/account", Some(&token), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.pointer("/user/username").and_then(|v| v.as_str()), Some("newname"));
        assert_eq!(body.pointer("/user/display_name").and_then(|v| v.as_str()), Some("New Name"));
        // An empty-string username is the guard's len < 1 case.
        let (status, body) = send(
            port,
            "PUT",
            "/v2/account",
            Some(&token),
            &json!({"username": ""}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Username invalid, must be 1-128 bytes.")
        );
        // DELETE drops the account and every session it holds.
        let (status, body) = send(port, "DELETE", "/v2/account", Some(&token), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
        // The session is gone, so GetAccount is now a 401.
        let (status, _) = send(port, "GET", "/v2/account", Some(&token), &json!({}));
        assert_eq!(status, 401);
    }

    #[test]
    fn healthcheck_answers_empty() {
        let (_s, port) = booted();
        let (status, body) = send(port, "GET", "/healthcheck", None, &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
    }
}