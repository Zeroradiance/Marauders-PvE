//! The native link/unlink surface — the port of the oracle's `api_link.go` /
//! `api_unlink.go`: ten link routes and ten unlink routes under
//! `/v2/account/link` and `/v2/account/unlink`, all POST, all session-gated
//! (the oracle's interceptor gates both clusters behind full user auth).
//!
//! The locally verifiable providers port in full: custom, device, email and
//! steam (steam through the house's real ticket verification, behind the
//! partner-configuration guard), plus the generic `/v2/account/link` and
//! `/v2/account/unlink` registry routes. The guard order, the oracle's exact
//! messages, and the last-identifier unlink rule all live in the nakama-auth
//! core (the oracle's core-layer link functions return gRPC statuses
//! directly); this layer only parses the body, applies the API-layer token
//! guards, and maps the returned code+message to a status.
//!
//! The external providers (apple/facebook/facebook-instant-game/gamecenter/
//! google) need a remote social client the house does not have. The house rule:
//! a link (or an unlink presenting a credential) answers the oracle's own
//! FailedPrecondition shape — "X authentication is not configured." — the exact
//! message the oracle's Apple guard uses for an unconfigured provider; an
//! unlink with no credential still ports faithfully, because the oracle's
//! no-token unlink is just a last-identifier-guarded no-op clear (the column
//! it clears is always NULL here).
//!
//! Documented divergences from the oracle:
//! - the oracle's facebook/google/gamecenter/facebook-instant-game link cores
//!   would attempt remote verification (failing with Unauthenticated offline)
//!   instead of answering not-configured; the house short-circuits to the same
//!   honest shape rather than faking a network round-trip;
//! - the house registers no runtime auth providers, so the generic link route
//!   answers the oracle's own NotFound for an unregistered provider, and the
//!   generic unlink always hits the last-identifier guard (the house's device
//!   rows are provider-less, so no provider-tagged row can ever match);
//! - the house's 39-operation hook set has no link/unlink operations, so these
//!   surfaces run without before/after hooks;
//! - request bodies follow the house's snake_case wire convention
//!   (`signed_player_info` rather than the proto's `signedPlayerInfo`).

use std::net::TcpStream;

use nakama_auth::AuthError;

use crate::http::{self, Request};
use crate::Server;

/// The grpc-gateway v2 `HTTPStatusFromCode` mapping (the house's shared
/// mapping: InvalidArgument → 400, NotFound → 404, PermissionDenied → 403,
/// Unauthenticated → 401, AlreadyExists → 409, Internal → 500, Unavailable →
/// 503, FailedPrecondition → 400, OutOfRange → 400, Unimplemented → 501).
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

fn body_str<'a>(body: &'a serde_json::Value, key: &str) -> &'a str {
    body.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

/// Handle a request whose path is a link/unlink route; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let (linking, rest) = if let Some(r) = req.path.strip_prefix("/v2/account/link") {
        (true, r)
    } else if let Some(r) = req.path.strip_prefix("/v2/account/unlink") {
        (false, r)
    } else {
        return false;
    };
    // Only the exact routes (empty or "/provider" suffixes), POST only;
    // anything else on the prefix falls through to the 404.
    if req.method != "POST" || (!rest.is_empty() && !rest.starts_with('/')) {
        return false;
    }

    // The oracle gates both clusters behind the session interceptor's default
    // branch; mirror the gate: no token or an unknown one is a 401.
    let token = http::query_param(&req.query, "token")
        .map(|s| s.to_string())
        .or_else(|| {
            http::header(&req.headers, "authorization")
                .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
        });
    let session = match token.as_deref().and_then(|tok| server.auth.session(tok).ok()) {
        Some(s) => s,
        None => {
            http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
            return true;
        }
    };
    let user_id = session.user_id;
    let body: serde_json::Value =
        serde_json::from_slice(&req.body).unwrap_or(serde_json::Value::Null);

    let result = if linking {
        link_route(server, &user_id, rest, &body)
    } else {
        unlink_route(server, &user_id, rest, &body)
    };

    match result {
        Ok(()) => {
            http::respond(stream, 200, "{}");
        }
        Err(AuthError::LinkRejected(code, msg)) => {
            http::respond(
                stream,
                status_from_code(code as i32),
                &serde_json::json!({"error": msg}).to_string(),
            );
        }
        // The core's link functions only ever return Ok or LinkRejected.
        Err(other) => {
            http::respond(
                stream,
                500,
                &serde_json::json!({"error": other.to_string()}).to_string(),
            );
        }
    }
    true
}

/// The ten link routes. The API-layer token guards (the oracle's api_link.go
/// nil/empty checks) run before the core, exactly where the oracle runs them.
fn link_route(
    server: &Server,
    user_id: &str,
    rest: &str,
    body: &serde_json::Value,
) -> Result<(), AuthError> {
    match rest {
        // The generic route: the house has no auth-provider registry, so every
        // lookup misses (the oracle's own NotFound).
        "" => nakama_auth::link_provider(body_str(body, "provider")),
        "/custom" => server.auth.link_custom(user_id, body_str(body, "id")),
        "/device" => server.auth.link_device(user_id, body_str(body, "id")),
        "/email" => server.auth.link_email(user_id, body_str(body, "email"), body_str(body, "password")),
        "/steam" => {
            let token = body
                .pointer("/account/token")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if token.is_empty() {
                // The oracle's api_link.go guard fires before the core's
                // config check.
                Err(AuthError::LinkRejected(
                    3,
                    "Steam access token is required.".into(),
                ))
            } else {
                server.auth.link_steam(user_id, token)
            }
        }
        "/apple" => {
            let token = body
                .pointer("/account/token")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if token.is_empty() {
                Err(AuthError::LinkRejected(3, "Apple ID token is required.".into()))
            } else {
                Err(nakama_auth::not_configured("Apple"))
            }
        }
        "/facebook" => {
            let token = body
                .pointer("/account/token")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if token.is_empty() {
                Err(AuthError::LinkRejected(
                    3,
                    "Facebook access token is required.".into(),
                ))
            } else {
                Err(nakama_auth::not_configured("Facebook"))
            }
        }
        "/google" => {
            let token = body
                .pointer("/account/token")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if token.is_empty() {
                Err(AuthError::LinkRejected(
                    3,
                    "Google access token is required.".into(),
                ))
            } else {
                Err(nakama_auth::not_configured("Google"))
            }
        }
        "/facebookinstantgame" => {
            if body_str(body, "signed_player_info").is_empty() {
                Err(AuthError::LinkRejected(
                    3,
                    "Signed Player Info for a Facebook Instant Game is required.".into(),
                ))
            } else {
                Err(nakama_auth::not_configured("Facebook Instant Game"))
            }
        }
        "/gamecenter" => Err(nakama_auth::not_configured("GameCenter")),
        _ => unreachable!("caller filtered unknown suffixes"),
    }
}

/// The ten unlink routes. The external-provider unlinks split on whether a
/// credential was presented: without one, the oracle's path is a
/// last-identifier-guarded no-op clear (ported faithfully); with one, the
/// oracle would verify remotely, so the house answers not-configured.
fn unlink_route(
    server: &Server,
    user_id: &str,
    rest: &str,
    body: &serde_json::Value,
) -> Result<(), AuthError> {
    match rest {
        "" => nakama_auth::unlink_provider(body_str(body, "provider")),
        "/custom" => server.auth.unlink_custom(user_id, body_str(body, "id")),
        "/device" => server.auth.unlink_device(user_id, body_str(body, "id")),
        "/email" => server.auth.unlink_email(user_id, body_str(body, "email")),
        "/steam" => server.auth.unlink_steam(user_id, body_str(body, "token")),
        "/apple" | "/facebook" | "/google" => {
            let token = body
                .pointer("/account/token")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // The oracle's unlink bodies carry the credential at the top level
            // (AccountApple/AccountFacebook/AccountGoogle), not nested.
            let token = if token.is_empty() {
                body_str(body, "token")
            } else {
                token
            };
            if token.is_empty() {
                server.auth.unlink_external(user_id)
            } else {
                let label = match rest {
                    "/apple" => "Apple",
                    "/facebook" => "Facebook",
                    _ => "Google",
                };
                Err(nakama_auth::not_configured(label))
            }
        }
        "/facebookinstantgame" => {
            if body_str(body, "signed_player_info").is_empty() {
                server.auth.unlink_external(user_id)
            } else {
                Err(nakama_auth::not_configured("Facebook Instant Game"))
            }
        }
        "/gamecenter" => {
            let presented = ["player_id", "bundle_id", "salt", "signature", "public_key_url"]
                .iter()
                .any(|k| !body_str(body, k).is_empty())
                || body.get("timestamp_seconds").and_then(|v| v.as_i64()) != Some(0);
            if presented {
                Err(nakama_auth::not_configured("GameCenter"))
            } else {
                server.auth.unlink_external(user_id)
            }
        }
        _ => unreachable!("caller filtered unknown suffixes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http::spawn;
    use nakama_auth::LAST_IDENTIFIER;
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

    fn session_for(port: u16, provider: &str, id: &str, username: &str) -> String {
        let (status, body) = send(
            port,
            "POST",
            &format!("/v2/account/{provider}"),
            None,
            &json!({"id": id, "username": username}),
        );
        assert_eq!(status, 200);
        body.get("token").and_then(|v| v.as_str()).unwrap().to_string()
    }

    fn err_of<'a>(body: &'a Value) -> &'a str {
        body.get("error").and_then(|v| v.as_str()).unwrap_or("")
    }

    #[test]
    fn link_surface_requires_session() {
        let (_s, port) = booted();
        // No token, and an unknown one, are both 401 on either cluster.
        for path in [
            "/v2/account/link/custom",
            "/v2/account/unlink/custom",
            "/v2/account/link",
        ] {
            let (status, _) = send(port, "POST", path, None, &json!({}));
            assert_eq!(status, 401, "{}", path);
            let (status, _) = send(port, "POST", path, Some("bogus"), &json!({}));
            assert_eq!(status, 401, "{}", path);
        }
        // Non-POST on the routes is not the surface (falls through to 404).
        let (status, _) = send(port, "GET", "/v2/account/link/custom", None, &json!({}));
        assert_eq!(status, 404);
        // A lookalike path without the separator is not a link route: it falls
        // through to the authenticate catch-all, which answers its existing
        // unknown-provider 400.
        let tok = session_for(port, "custom", "user-1", "alice");
        let (status, body) = send(port, "POST", "/v2/account/linkcustom", Some(&tok), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "unknown provider");
    }

    #[test]
    fn link_custom_flow_and_last_identifier() {
        let (server, port) = booted();
        let alice = session_for(port, "custom", "user-1", "alice");
        let alice_id = "custom-user-1";
        // Happy path.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/custom",
            Some(&alice),
            &json!({"id": "zero-alpha"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
        assert_eq!(
            server.auth.get_user(alice_id).unwrap().custom_id.as_deref(),
            Some("zero-alpha")
        );
        // Validation guard.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/custom",
            Some(&alice),
            &json!({"id": "short"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            err_of(&body),
            "Invalid custom ID, must be 6-128 bytes."
        );
        // The id is unique across accounts.
        let bob = session_for(port, "custom", "user-2", "bob");
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/custom",
            Some(&bob),
            &json!({"id": "zero-alpha"}),
        );
        assert_eq!(status, 409);
        assert_eq!(err_of(&body), "Custom ID is already in use.");
        // Unlinking the only identifier is the last-identifier rejection.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink/custom",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 403);
        assert_eq!(err_of(&body), LAST_IDENTIFIER);
        // A second identifier lets the custom unlink through.
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/link/device",
            Some(&alice),
            &json!({"id": "device-one"}),
        );
        assert_eq!(status, 200);
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/unlink/custom",
            Some(&alice),
            &json!({"id": "zero-alpha"}),
        );
        assert_eq!(status, 200);
        assert_eq!(server.auth.get_user(alice_id).unwrap().custom_id, None);
    }

    #[test]
    fn link_device_flow() {
        let (server, port) = booted();
        let alice = session_for(port, "custom", "user-1", "alice");
        let bob = session_for(port, "custom", "user-2", "bob");
        // Length guard.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/device",
            Some(&alice),
            &json!({"id": "short"}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Device ID invalid, must be 10-128 bytes.");
        // Idempotent re-link, then a foreign conflict.
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/link/device",
            Some(&alice),
            &json!({"id": "device-one"}),
        );
        assert_eq!(status, 200);
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/link/device",
            Some(&alice),
            &json!({"id": "device-one"}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/device",
            Some(&bob),
            &json!({"id": "device-one"}),
        );
        assert_eq!(status, 409);
        assert_eq!(err_of(&body), "Device ID already in use.");
        // Device auth registers its device row, so the unlink guard sees it.
        let dev = session_for(port, "device", "device-xyz-1234", "");
        let dev_id = "device-xyz-1234";
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink/device",
            Some(&dev),
            &json!({"id": dev_id}),
        );
        assert_eq!(status, 403);
        assert_eq!(err_of(&body), LAST_IDENTIFIER);
        assert!(server.auth.get_user(dev_id).is_ok());
    }

    #[test]
    fn link_email_flow() {
        let (server, port) = booted();
        let alice = session_for(port, "custom", "user-1", "alice");
        let alice_id = "custom-user-1";
        // Format guard.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/email",
            Some(&alice),
            &json!({"email": "user-a.example.com", "password": "password1"}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Invalid email address format.");
        // Password-length guard.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/email",
            Some(&alice),
            &json!({"email": "user-a@example.com", "password": "short"}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Password must be at least 8 characters long.");
        // Happy path: lowercased email + salted hash record.
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/link/email",
            Some(&alice),
            &json!({"email": "User-A@Example.com", "password": "password1"}),
        );
        assert_eq!(status, 200);
        let acc = server.auth.get_user(alice_id).unwrap();
        assert_eq!(acc.email.as_deref(), Some("user-a@example.com"));
        assert!(acc.password.as_deref().unwrap().len() == 97);
        // Duplicate across accounts.
        let bob = session_for(port, "custom", "user-2", "bob");
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/email",
            Some(&bob),
            &json!({"email": "user-a@example.com", "password": "password2"}),
        );
        assert_eq!(status, 409);
        assert_eq!(err_of(&body), "Email is already in use.");
        // Unlink email with another identifier present; the password goes too.
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/link/custom",
            Some(&alice),
            &json!({"id": "zero-alpha"}),
        );
        assert_eq!(status, 200);
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/unlink/email",
            Some(&alice),
            &json!({"email": "USER-A@EXAMPLE.COM"}),
        );
        assert_eq!(status, 200);
        let acc = server.auth.get_user(alice_id).unwrap();
        assert_eq!(acc.email, None);
        assert_eq!(acc.password, None);
    }

    #[test]
    fn steam_and_external_preconditions() {
        let (_s, port) = booted();
        let alice = session_for(port, "custom", "user-1", "alice");
        // Steam link: the API token guard fires before the config check.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/steam",
            Some(&alice),
            &json!({"account": {"token": ""}}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Steam access token is required.");
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/steam",
            Some(&alice),
            &json!({"account": {"token": "ticket"}}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Steam authentication is not configured.");
        // Apple: API guard first, then the house's not-configured answer.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/apple",
            Some(&alice),
            &json!({"account": {"token": ""}}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Apple ID token is required.");
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/apple",
            Some(&alice),
            &json!({"account": {"token": "id-token"}}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Apple authentication is not configured.");
        // Facebook Instant Game guard.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link/facebookinstantgame",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            err_of(&body),
            "Signed Player Info for a Facebook Instant Game is required."
        );
        // Generic link: no provider registry, so the oracle's NotFound.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/link",
            Some(&alice),
            &json!({"provider": "SteamId", "payload": {}}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            err_of(&body),
            "Authentication provider not found: steamid"
        );
        // Generic unlink: provider name required, then the last-identifier
        // guard (no provider-tagged device rows exist).
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink",
            Some(&alice),
            &json!({"provider": ""}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "A provider name must be supplied.");
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink",
            Some(&alice),
            &json!({"provider": "steam"}),
        );
        assert_eq!(status, 403);
        assert_eq!(err_of(&body), LAST_IDENTIFIER);
    }

    #[test]
    fn unlink_external_noop_clears_under_guard() {
        let (server, port) = booted();
        let alice = session_for(port, "custom", "user-1", "alice");
        let alice_id = "custom-user-1";
        // A fresh account has no identifiers: the no-op external unlink is the
        // last-identifier rejection.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink/google",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 403);
        assert_eq!(err_of(&body), LAST_IDENTIFIER);
        // With an identifier the no-op succeeds (the column never existed).
        let (status, _) = send(
            port,
            "POST",
            "/v2/account/link/custom",
            Some(&alice),
            &json!({"id": "zero-alpha"}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink/google",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
        assert_eq!(
            server.auth.get_user(alice_id).unwrap().custom_id.as_deref(),
            Some("zero-alpha")
        );
        // Presenting a credential flips to the not-configured answer.
        let (status, body) = send(
            port,
            "POST",
            "/v2/account/unlink/apple",
            Some(&alice),
            &json!({"token": "id-token"}),
        );
        assert_eq!(status, 400);
        assert_eq!(err_of(&body), "Apple authentication is not configured.");
    }
}