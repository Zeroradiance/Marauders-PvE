//! The native event surface — the port of the oracle's `api_event.go` handler
//! at its grpc-gateway path:
//!
//! - `POST /v2/event` — `Event` (`{name, properties, timestamp, external}`
//!   body), the one native surface with no persistence layer: the oracle hands
//!   the event to the runtime's custom event handler and returns empty.
//!
//! The oracle's `Event` RPC runs, in order: the `BeforeEvent` hook (which may
//! reject the call with a gRPC code, or return a nil result to mean "the
//! requested resource is disabled" → NotFound), forces `external = true` on
//! every client-sent event, enqueues the event onto the runtime's bounded worker
//! queue for the registered `Event()` handler (fire-and-forget — handler errors
//! are swallowed into logs and never reach the response), runs the `AfterEvent`
//! hook (observation only), and returns an empty 200. The happy path is therefore
//! always a 200; the only non-200 outcomes are the session gate and a
//! `BeforeEvent` rejection.
//!
//! Like the oracle's API methods this is session-gated (the `Event` RPC falls to
//! the interceptor's default full-user-auth branch): no token, or an unknown
//! one, is a 401.
//!
//! Documented divergences from the oracle:
//! - the oracle's event queue is asynchronous (a bounded pool of workers draining
//!   a channel); the house dispatches the event inline to the registered handler
//!   (`Runtime::dispatch_event`). The handler has no failure channel either way,
//!   so the observable contract — the response never reflects handler work — is
//!   preserved;
//! - `BeforeEvent`/`AfterEvent` are the house runtime's hook-bus subscribers
//!   (`Hook::BeforeEvent` / `Hook::AfterEvent`) rather than the oracle's single
//!   last-registered function; a rejection is the first `Err`, a disabled signal
//!   is an `Ok(null)` result, and any `Ok(...)` result replaces the event;
//! - the event's `timestamp` is a unix-second integer (the house convention) — a
//!   client-sent RFC3339 string is treated as unset (0) rather than parsed;
//! - the `BeforeEvent` rejection body carries the hook's gRPC `code` alongside
//!   the message (the gateway would otherwise surface only the status).

use std::collections::BTreeMap;
use std::net::TcpStream;

use serde_json::{json, Value};

use nakama_runtime::{CallContext, Event, Hook};

use crate::http::{self, Request};
use crate::Server;

/// The grpc-gateway v2 `HTTPStatusFromCode` mapping, used for `BeforeEvent`
/// hook rejections (the hook's gRPC code becomes the HTTP status). Matches the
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

/// Serialize an event for the hook bus payload.
fn event_to_json(event: &Event) -> Value {
    json!({
        "name": event.name,
        "properties": event.properties,
        "timestamp": event.timestamp,
        "external": event.external,
    })
}

/// Parse the `properties` object leniently: only string values are kept.
fn parse_properties(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(|v| v.as_object())
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Handle a request whose path is the event route; returns true when the path
/// was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // The gateway registers only POST /v2/event; anything else falls through.
    if req.path != "/v2/event" || req.method != "POST" {
        return false;
    }
    // The oracle's Event RPC runs behind the session interceptor's default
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
        return true;
    };
    let ctx = CallContext {
        user_id: session.user_id.clone(),
        username: session.username.clone(),
        session_id: token.clone().unwrap_or_default(),
        ..Default::default()
    };

    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let mut event = Event {
        name: body.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        properties: parse_properties(body.get("properties")),
        timestamp: body.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0),
        external: body.get("external").and_then(|v| v.as_bool()).unwrap_or(false),
    };

    // BeforeEvent hook: reject on the first Err, treat an Ok(null) as the
    // oracle's "resource disabled" nil result, and let any Ok(...) replace the
    // event.
    let results = server.runtime.emit_hook(Hook::BeforeEvent, &ctx, event_to_json(&event));
    for result in results {
        match result {
            Err(e) => {
                let status = status_from_code(e.code);
                http::respond(
                    stream,
                    status,
                    &json!({"error": e.message, "code": e.code}).to_string(),
                );
                return true;
            }
            Ok(Value::Null) => {
                http::respond(stream, 404, r#"{"error":"Requested resource was not found."}"#);
                return true;
            }
            Ok(v) => {
                event.name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                event.properties = parse_properties(v.get("properties"));
                event.timestamp = v.get("timestamp").and_then(|x| x.as_i64()).unwrap_or(event.timestamp);
                event.external = v.get("external").and_then(|x| x.as_bool()).unwrap_or(event.external);
            }
        }
    }

    // Always mark events received through this handler as external.
    event.external = true;

    // Hand the event to the registered custom event handler (the oracle's
    // fire-and-forget queue dispatch, inline here).
    server.runtime.dispatch_event(&ctx, &event);

    // AfterEvent hook: observation only, its results are discarded.
    server.runtime.emit_hook(Hook::AfterEvent, &ctx, event_to_json(&event));

    http::respond(stream, 200, "{}");
    true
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
    use std::sync::{Arc, Mutex};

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
    fn event_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "POST", "/v2/event", None, &json!({"name": "x"}));
        assert_eq!(status, 401);
        // An unknown token is also a 401.
        let (status, _) = send(port, "POST", "/v2/event", Some("bogus"), &json!({"name": "x"}));
        assert_eq!(status, 401);
        // Non-POST methods on the path are not the event route (fall through).
        let (status, _) = send(port, "GET", "/v2/event", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn event_dispatches_to_handler_and_forces_external() {
        let (server, port) = booted();
        #[derive(Debug, Clone)]
        struct Seen {
            name: String,
            mode: String,
            external: bool,
            user: String,
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        server.runtime.register_event_handler(Arc::new(move |_ctx, evt: &nakama_runtime::Event| {
            sink.lock().unwrap().push(Seen {
                name: evt.name.clone(),
                mode: evt.properties.get("mode").cloned().unwrap_or_default(),
                external: evt.external,
                user: _ctx.user_id.clone(),
            });
        }));
        let alice = session_for(port, "user-1", "alice");
        // The client sends external:false; the handler must see external:true.
        let (status, body) = send(
            port,
            "POST",
            "/v2/event",
            Some(&alice),
            &json!({"name": "match_started", "properties": {"mode": "pve"}, "external": false}),
        );
        assert_eq!(status, 200);
        assert_eq!(body, json!({}));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].name, "match_started");
        assert_eq!(seen[0].mode, "pve");
        assert!(seen[0].external);
        assert_eq!(seen[0].user, "steam-user-1");
    }

    #[test]
    fn event_before_hook_can_reject_or_disable() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // A rejection hook (PermissionDenied) → 403 with the hook's code.
        server.runtime.register_hook(
            Hook::BeforeEvent,
            Arc::new(|_ctx, _p| Err(RpcError { message: "blocked by hook".into(), code: 7 })),
        );
        let (status, body) = send(port, "POST", "/v2/event", Some(&alice), &json!({"name": "x"}));
        assert_eq!(status, 403);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("blocked by hook"));
        assert_eq!(body.get("code").and_then(|v| v.as_i64()), Some(7));
    }

    #[test]
    fn event_before_hook_null_result_is_disabled() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // An Ok(null) result is the oracle's "resource disabled" nil → 404.
        server.runtime.register_hook(
            Hook::BeforeEvent,
            Arc::new(|_ctx, _p| Ok(Value::Null)),
        );
        let (status, body) = send(port, "POST", "/v2/event", Some(&alice), &json!({"name": "x"}));
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Requested resource was not found.")
        );
    }

    #[test]
    fn event_after_hook_observes_without_affecting_response() {
        let (server, port) = booted();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        server.runtime.register_hook(
            Hook::AfterEvent,
            Arc::new(move |_ctx, p| {
                sink.lock().unwrap().push(p.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string());
                // An Err from an after hook is an observation, never a rejection.
                if p.get("name").and_then(|v| v.as_str()) == Some("boom") {
                    return Err(RpcError { message: "ignored".into(), code: 13 });
                }
                Ok(p)
            }),
        );
        let alice = session_for(port, "user-1", "alice");
        let (status, _) = send(port, "POST", "/v2/event", Some(&alice), &json!({"name": "fine"}));
        assert_eq!(status, 200);
        // Even the event that makes the after hook Err still returns 200.
        let (status, _) = send(port, "POST", "/v2/event", Some(&alice), &json!({"name": "boom"}));
        assert_eq!(status, 200);
        assert_eq!(*seen.lock().unwrap(), vec!["fine".to_string(), "boom".to_string()]);
    }
}