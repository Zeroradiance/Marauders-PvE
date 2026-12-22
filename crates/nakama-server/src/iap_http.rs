//! The native IAP surface — the port of the oracle's `api_purchase.go` and
//! `api_subscription.go` handlers, at the grpc-gateway paths their protos
//! declare:
//!
//! - `POST /v2/iap/purchase/{provider}` — the unified `ValidatePurchase`
//!   dispatch (offline-trust: the payload carries the client-presented
//!   purchase list),
//! - `POST /v2/iap/subscription/{provider}` — the unified `ValidateSubscription`
//!   dispatch (offline-trust),
//! - `POST /v2/iap/subscription` — `ListSubscriptions` for the session user
//!   (limit + cursor body; the oracle's limit check rejects 0 and >100 with
//!   its own message, which says "1 and 1000" — mirrored verbatim, quirk
//!   included),
//! - `GET /v2/iap/subscription/{product_id}` — `GetSubscription`,
//! - the per-store literals `POST /v2/iap/purchase/{apple|google|huawei|
//!   facebookinstant|samsung}` and `POST /v2/iap/subscription/{apple|google}`.
//!
//! Like the oracle's API methods these are session-gated: no token, or an
//! unknown one, is a 401. The per-store literals need store credentials and
//! outbound network, which this offline/self-hosted build does not carry
//! (the parked item shared with `nakama-core`'s purchase/subscription store
//! layers): they answer with the oracle's own unconfigured
//! `FailedPrecondition` texts where the oracle gates on config (apple,
//! google, huawei, facebookinstant), and where the oracle has no config gate
//! (samsung) with this port's documented parked text. The unified endpoints
//! are the live surface.

use std::net::TcpStream;

use nakama_core::SubscriptionError;
use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

/// Handle a request whose path starts with `/v2/iap/`; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/v2/iap/") {
        return false;
    }
    // The oracle's API methods run behind the session interceptor; mirror the
    // gate: no token or an unknown one is a 401.
    let token = http::query_param(&req.query, "token").map(|s| s.to_string()).or_else(|| {
        http::header(&req.headers, "authorization")
            .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
    });
    let session = token.as_deref().and_then(|tok| server.auth.session(tok).ok());
    let Some(session) = session else {
        http::respond(stream, 401, r#"{"error":"unauthorized"}"#);
        return true;
    };
    let user_id = session.user_id.clone();
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    // The oracle's persist flag defaults to true when unset.
    let persist = body.get("persist").and_then(|v| v.as_bool()).unwrap_or(true);

    let rest = req.path.strip_prefix("/v2/iap/").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match (req.method.as_str(), segs.as_slice()) {
        // List the session user's subscriptions (exact path).
        ("POST", ["subscription"]) => {
            let limit = match body.get("limit").and_then(|v| v.as_i64()) {
                None => None,
                Some(l) if !(1..=100).contains(&l) => {
                    // The oracle's message says 1000 while checking 100; mirrored
                    // verbatim.
                    http::respond(
                        stream,
                        400,
                        r#"{"error":"Invalid limit - limit must be between 1 and 1000."}"#,
                    );
                    return true;
                }
                Some(l) => Some(l as usize),
            };
            let cursor = body.get("cursor").and_then(|v| v.as_str());
            match server
                .subscriptions
                .list_subscriptions(Some(&user_id), limit, cursor, None, None, None)
            {
                Ok(list) => http::respond(stream, 200, &json!(list).to_string()),
                Err(e) => http::respond(stream, 400, &json!({"error": e.to_string()}).to_string()),
            }
        }
        // Get the session user's subscription by product id.
        ("GET", ["subscription", product_id]) => {
            match server
                .subscriptions
                .get_subscription_by_product_id(&user_id, product_id)
            {
                Ok(sub) => http::respond(stream, 200, &json!(sub).to_string()),
                Err(SubscriptionError::NotFound) => {
                    http::respond(stream, 404, r#"{"error":"subscription not found"}"#);
                }
                Err(e) => http::respond(stream, 400, &json!({"error": e.to_string()}).to_string()),
            }
        }
        // Per-store literals before the unified `{provider}` arm.
        ("POST", ["subscription", "apple"]) | ("POST", ["purchase", "apple"]) => {
            apple_receipt_or_unconfigured(stream, &body);
        }
        ("POST", ["subscription", "google"]) => {
            http::respond(stream, 400, r#"{"error":"Google IAP is not configured."}"#);
        }
        ("POST", ["purchase", "google"]) => {
            http::respond(stream, 400, r#"{"error":"Google IAP is not configured."}"#);
        }
        ("POST", ["purchase", "huawei"]) => {
            http::respond(stream, 400, r#"{"error":"Huawei IAP is not configured."}"#);
        }
        ("POST", ["purchase", "facebookinstant"]) => {
            http::respond(stream, 400, r#"{"error":"Facebook Instant IAP is not configured."}"#);
        }
        ("POST", ["purchase", "samsung"]) => {
            if body.get("purchase_id").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                http::respond(stream, 400, r#"{"error":"Purchase ID cannot be empty."}"#);
            } else {
                // The oracle has no config gate for Samsung (it calls the
                // store API directly); this port's parked text, documented.
                http::respond(
                    stream,
                    400,
                    r#"{"error":"Samsung IAP validation is parked in this offline build."}"#,
                );
            }
        }
        // Unified provider dispatches.
        ("POST", ["subscription", provider]) => {
            match server
                .subscriptions
                .validate_subscription(provider, &user_id, &body, persist)
            {
                Ok(subs) => http::respond(stream, 200, &json!({"subscription": subs}).to_string()),
                Err(e) => http::respond(stream, 400, &json!({"error": e.to_string()}).to_string()),
            }
        }
        ("POST", ["purchase", provider]) => {
            match server.purchases.validate_purchase(provider, &user_id, &body, persist) {
                Ok(purchases) => {
                    http::respond(stream, 200, &json!({"purchases": purchases}).to_string())
                }
                Err(e) => http::respond(stream, 400, &json!({"error": e.to_string()}).to_string()),
            }
        }
        _ => {
            http::respond(stream, 404, r#"{"error":"not found"}"#);
        }
    }
    true
}

/// The apple handlers check the receipt first (`InvalidArgument`), then the
/// core validator's config gate — which this offline build never passes, so
/// the oracle's own unconfigured text answers.
fn apple_receipt_or_unconfigured(stream: &mut TcpStream, body: &Value) {
    if body.get("receipt").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        http::respond(stream, 400, r#"{"error":"Receipt cannot be empty."}"#);
    } else {
        http::respond(stream, 400, r#"{"error":"Apple IAP is not configured."}"#);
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

    fn booted() -> (Arc<Server>, u16) {
        let server = Arc::new(Server::boot(Config::test()));
        let port = spawn(server.clone(), 0).unwrap();
        (server, port)
    }

    fn send(
        port: u16,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &Value,
    ) -> (u16, Value) {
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
    fn iap_surface_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(
            port,
            "POST",
            "/v2/iap/purchase/myiap",
            None,
            &json!({}),
        );
        assert_eq!(status, 401);
    }

    #[test]
    fn unified_purchase_validate_round_trip() {
        let (server, port) = booted();
        server.purchases.register_provider("myiap", 5001).unwrap();
        let token = session_token(port);
        let payload = json!({"purchases": [
            {"transaction_id": "tx-1", "product_id": "gems_100", "purchase_time": 1700000000, "environment": 1}
        ]});
        let (status, body) =
            send(port, "POST", "/v2/iap/purchase/myiap", Some(&token), &payload);
        assert_eq!(status, 200);
        let purchases = body.get("purchases").and_then(|v| v.as_array()).unwrap();
        assert_eq!(purchases.len(), 1);
        assert_eq!(purchases[0].get("transaction_id").and_then(|v| v.as_str()), Some("tx-1"));
        // Replay: seen before.
        let (status, body) =
            send(port, "POST", "/v2/iap/purchase/myiap", Some(&token), &payload);
        assert_eq!(status, 200);
        let purchases = body.get("purchases").and_then(|v| v.as_array()).unwrap();
        assert_eq!(purchases[0].get("seen_before").and_then(|v| v.as_bool()), Some(true));
        // Unknown provider.
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/purchase/ghost",
            Some(&token),
            &payload,
        );
        assert_eq!(status, 400);
        assert!(body.get("error").and_then(|v| v.as_str()).unwrap().contains("provider not found"));
    }

    #[test]
    fn subscription_end_to_end() {
        let (server, port) = booted();
        server.subscriptions.register_provider("myiap", 5001).unwrap();
        let token = session_token(port);
        let payload = json!({"subscriptions": [
            {"original_transaction_id": "otid-1", "product_id": "gems_100", "purchase_time": 1700000000, "environment": 1, "expire_time": 1700086400}
        ]});
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/subscription/myiap",
            Some(&token),
            &payload,
        );
        assert_eq!(status, 200);
        assert_eq!(
            body.get("subscription").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(1)
        );
        // Get by product id.
        let (status, _) =
            send(port, "GET", "/v2/iap/subscription/gems_100", Some(&token), &json!({}));
        assert_eq!(status, 200);
        let (status, _) =
            send(port, "GET", "/v2/iap/subscription/nope", Some(&token), &json!({}));
        assert_eq!(status, 404);
        // List.
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/subscription",
            Some(&token),
            &json!({"limit": 10}),
        );
        assert_eq!(status, 200);
        assert_eq!(
            body.get("subscriptions").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(1)
        );
        // Limit validation (the oracle's 1-vs-1000 message quirk).
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/subscription",
            Some(&token),
            &json!({"limit": 0}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 1000.")
        );
        // Bad cursor.
        let (status, _) = send(
            port,
            "POST",
            "/v2/iap/subscription",
            Some(&token),
            &json!({"cursor": "!!!"}),
        );
        assert_eq!(status, 400);
    }

    #[test]
    fn per_store_endpoints_answer_unconfigured() {
        let (_s, port) = booted();
        let token = session_token(port);
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/purchase/apple",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Receipt cannot be empty.")
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/purchase/apple",
            Some(&token),
            &json!({"receipt": "x"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Apple IAP is not configured.")
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/subscription/google",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Google IAP is not configured.")
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/purchase/samsung",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Purchase ID cannot be empty.")
        );
        let (status, body) = send(
            port,
            "POST",
            "/v2/iap/purchase/samsung",
            Some(&token),
            &json!({"purchase_id": "p1"}),
        );
        assert_eq!(status, 400);
        assert!(body
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap()
            .contains("parked"));
    }
}