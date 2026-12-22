//! The native channel surface — the port of the oracle's `api_channel.go`
//! `ListChannelMessages` RPC at its grpc-gateway path
//! `GET /v2/channel/{channel_id}`.
//!
//! The oracle guards, in order: the empty-channel-ID 400, the limit guard
//! (default 1, 1..100), the forward flag (default true), `ChannelIdToStream`,
//! and then inside the core the cursor decode/validation, the permission gate
//! (group channels need a group→user edge with state <= 2; DM channels need the
//! caller to be one of the two participants), and the keyset listing. The house
//! mirrors that order exactly, including the rule that a cursor error wins over
//! a permission error (the core validates the cursor before the gate runs).
//!
//! The oracle runs the `BeforeListChannelMessages`/`AfterListChannelMessages`
//! hooks around the listing. The house's runtime hook set (39 operations x
//! before/after) does not include the channel-list operation, so this surface
//! runs without before/after hooks (a documented divergence); it is otherwise a
//! straight read of the router's persisted channel history.
//!
//! Documented divergences from the oracle:
//! - the house's history lives in the realtime router's in-memory log (standing
//!   in for the oracle's `message` table), so listings are per-process and
//!   every persisted message is `persistent: true`;
//! - the cursor is base64url(JSON) of the house's `ListCursor` rather than the
//!   oracle's gob, and the house does not attempt the oracle's StdEncoding
//!   backwards-compat fallback (it never minted std-base64 cursors);
//! - an unparseable `limit` query value falls back to the default (the house's
//!   numeric-query convention) instead of the gateway's parse 400;
//! - wire keys follow the house's snake_case convention, timestamps are UNIX
//!   nanos rather than the gateway's ISO strings, and the per-mode fields
//!   (room_name/group_id/user_id_one/user_id_two) are omitted when unset
//!   rather than emitted as empty strings;
//! - absent cursors are emitted as `""` (the party-list precedent) matching the
//!   oracle's empty-string cursor fields.

use std::net::TcpStream;

use nakama_core::group::GROUP_MEMBER;
use nakama_realtime::{
    channel_id_to_stream, channel_messages_list, stream_mode, ChannelError, ListCursor,
};
use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::Server;

const B64_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// base64url (RFC 4648 §5, no padding) encode — no external deps, matching the
/// house's base64url(JSON) cursor convention.
fn b64url_encode(input: &[u8]) -> String {
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(n & 63) as usize] as char);
        }
    }
    out
}

/// base64url decode; `None` on a character outside the alphabet.
fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for c in input.bytes() {
        let val = B64_ALPHABET.iter().position(|&x| x == c)? as u32;
        acc = (acc << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The list cursor on the wire: base64url(JSON) of the house's `ListCursor`.
fn encode_list_cursor(cursor: &ListCursor) -> String {
    let text = serde_json::to_string(cursor).unwrap_or_default();
    b64url_encode(text.as_bytes())
}

fn decode_list_cursor(cursor: &str) -> Option<ListCursor> {
    let bytes = b64url_decode(cursor)?;
    serde_json::from_slice(&bytes).ok()
}

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// Handle a request whose path is the channel-list route; returns true when the
/// path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    // The gateway registers only GET /v2/channel/{channel_id} — exactly one
    // path segment; anything else falls through.
    let Some(rest) = req.path.strip_prefix("/v2/channel") else {
        return false;
    };
    if req.method != "GET" || !rest.starts_with('/') {
        return false;
    }
    let channel_id = &rest[1..];
    if channel_id.contains('/') {
        return false;
    }

    // The oracle's ListChannelMessages runs behind the session interceptor's
    // default branch; mirror the gate: no token or an unknown one is a 401.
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

    // The oracle's empty-channel-ID guard (the RPC can be reached with an
    // empty id; the gateway hands the empty segment through).
    if channel_id.is_empty() {
        http::respond(stream, 400, r#"{"error":"Invalid channel ID."}"#);
        return true;
    }

    // The oracle's limit guard: default 1, between 1 and 100.
    let limit = match query_num(&req.query, "limit") {
        None => 1,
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
    let forward = http::query_param(&req.query, "forward").map(|v| v == "true").unwrap_or(true);

    // Channel ID → stream (the oracle converts before decoding the cursor).
    let chan = match channel_id_to_stream(channel_id) {
        Ok(s) => s,
        Err(_) => {
            http::respond(stream, 400, r#"{"error":"Invalid channel ID."}"#);
            return true;
        }
    };

    // The cursor: base64url(JSON) on the house's wire; an undecodable one is
    // the oracle's cursor 400.
    let cursor = match http::query_param(&req.query, "cursor") {
        None | Some("") => None,
        Some(raw) => match decode_list_cursor(raw) {
            Some(c) => Some(c),
            None => {
                http::respond(stream, 400, r#"{"error":"Cursor is invalid or expired."}"#);
                return true;
            }
        },
    };

    // The core validates the cursor against the stream/direction and runs the
    // keyset listing; the oracle's permission gate sits between the two, so a
    // cursor error must win over a permission error (hence listing first).
    let history = server.router.channel_history();
    let listing = match channel_messages_list(&history, &chan, channel_id, limit, forward, cursor.as_ref())
    {
        Ok(l) => l,
        Err(ChannelError::InvalidCursor) => {
            http::respond(stream, 400, r#"{"error":"Cursor is invalid or expired."}"#);
            return true;
        }
        Err(ChannelError::InvalidChannelId) => {
            http::respond(stream, 400, r#"{"error":"Invalid channel ID."}"#);
            return true;
        }
    };

    // The oracle's permission gate (core ChannelMessagesList): group channels
    // need a group→user edge with state <= GROUP_MEMBER (a missing edge is
    // "not allowed"); DM channels need the caller to be a participant; channel
    // streams are open.
    match chan.mode {
        stream_mode::GROUP => {
            let allowed = server
                .groups
                .user_state(&chan.subject, &user_id)
                .is_some_and(|s| s <= GROUP_MEMBER);
            if !allowed {
                http::respond(stream, 400, r#"{"error":"Group not found."}"#);
                return true;
            }
        }
        // A DM the caller is not a participant of is the oracle's channel 400.
        stream_mode::DM if chan.subject != user_id && chan.subcontext != user_id => {
            http::respond(stream, 400, r#"{"error":"Channel not found."}"#);
            return true;
        }
        _ => {}
    }

    let messages: Vec<Value> = listing
        .messages
        .iter()
        .map(|m| serde_json::to_value(m).unwrap_or(Value::Null))
        .collect();
    let encode = |c: &Option<ListCursor>| c.as_ref().map(encode_list_cursor).unwrap_or_default();
    http::respond(
        stream,
        200,
        &json!({
            "messages": messages,
            "next_cursor": encode(&listing.next_cursor),
            "prev_cursor": encode(&listing.prev_cursor),
            "cacheable_cursor": encode(&listing.cacheable_cursor),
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
    use nakama_protocol::Envelope;
    use nakama_realtime::op;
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

    /// Seed n messages on a channel through the router, a few ms apart so the
    /// keyset order is unambiguous.
    fn seed(server: &Server, channel: &str, n: usize) {
        for i in 0..n {
            server.router.route(
                "steam-user-1",
                Envelope {
                    cid: format!("c{i}"),
                    code: op::CHANNEL_MESSAGE,
                    payload: Some(json!({"channel": channel, "content": format!("m{i}")})),
                },
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn channel_list_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/channel/2...crew", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "GET", "/v2/channel/2...crew", Some("bogus"), &json!({}));
        assert_eq!(status, 401);
        // Non-GET on the path is not the route (falls through to the 404).
        let (status, _) = send(port, "POST", "/v2/channel/2...crew", None, &json!({}));
        assert_eq!(status, 404);
    }

    #[test]
    fn channel_list_guards() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        seed(&server, "2...crew", 2);
        // The limit guard: default 1, 1..100.
        let (status, body) = send(port, "GET", "/v2/channel/2...crew?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
        let (status, _) = send(port, "GET", "/v2/channel/2...crew?limit=101", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        // The empty channel id and the unparseable ones are the oracle's 400.
        let (status, body) = send(port, "GET", "/v2/channel/", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid channel ID."));
        let (status, body) = send(port, "GET", "/v2/channel/crew", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid channel ID."));
        // A two-dot channel id (mode + label only) is missing a segment.
        let (status, body) = send(port, "GET", "/v2/channel/2..crew", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Invalid channel ID."));
    }

    #[test]
    fn channel_list_lists_and_paginates() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        seed(&server, "2...crew", 4);
        // Default limit is 1: the oldest message + a next cursor.
        let (status, body) = send(port, "GET", "/v2/channel/2...crew", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let messages = body.get("messages").and_then(|v| v.as_array()).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].get("content").and_then(|v| v.as_str()), Some("m0"));
        // The per-mode field is filled for the channel stream.
        assert_eq!(messages[0].get("room_name").and_then(|v| v.as_str()), Some("crew"));
        assert_eq!(messages[0].get("sender_id").and_then(|v| v.as_str()), Some("steam-user-1"));
        let next = body.get("next_cursor").and_then(|v| v.as_str()).unwrap().to_string();
        assert!(!next.is_empty());
        // Absent cursors are the empty string.
        assert_eq!(body.get("prev_cursor").and_then(|v| v.as_str()), Some(""));
        assert!(!body.get("cacheable_cursor").and_then(|v| v.as_str()).unwrap().is_empty());
        // Paginate with limit 2: two pages, the second without a next cursor.
        let (status, body) = send(port, "GET", "/v2/channel/2...crew?limit=2", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let next = body.get("next_cursor").and_then(|v| v.as_str()).unwrap().to_string();
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/channel/2...crew?limit=2&cursor={next}"),
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        let messages = body.get("messages").and_then(|v| v.as_array()).unwrap();
        assert_eq!(messages[0].get("content").and_then(|v| v.as_str()), Some("m2"));
        assert_eq!(messages[1].get("content").and_then(|v| v.as_str()), Some("m3"));
        assert_eq!(body.get("next_cursor").and_then(|v| v.as_str()), Some(""));
        // The prev cursor of that page walks back to m0/m1 (flip to normal order).
        let prev = body.get("prev_cursor").and_then(|v| v.as_str()).unwrap().to_string();
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/channel/2...crew?limit=2&cursor={prev}"),
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        let messages = body.get("messages").and_then(|v| v.as_array()).unwrap();
        assert_eq!(messages[0].get("content").and_then(|v| v.as_str()), Some("m0"));
        assert_eq!(messages[1].get("content").and_then(|v| v.as_str()), Some("m1"));
        // A backward listing is newest-first.
        let (status, body) = send(port, "GET", "/v2/channel/2...crew?limit=2&forward=false", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let messages = body.get("messages").and_then(|v| v.as_array()).unwrap();
        assert_eq!(messages[0].get("content").and_then(|v| v.as_str()), Some("m3"));
        assert_eq!(messages[1].get("content").and_then(|v| v.as_str()), Some("m2"));
        // An undecodable cursor is the oracle's cursor 400.
        let (status, body) = send(
            port,
            "GET",
            "/v2/channel/2...crew?cursor=!!!not-base64!!!",
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Cursor is invalid or expired.")
        );
        // A forward cursor on a backward request is the same 400 (direction mismatch).
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/channel/2...crew?limit=2&forward=false&cursor={next}"),
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Cursor is invalid or expired.")
        );
    }

    #[test]
    fn channel_list_group_permission() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let carol = session_for(port, "steam-user-9", "carol");
        // Steam sessions carry the provider-prefixed id; seed the group under it.
        let group = server
            .groups
            .create("steam-user-1", "steam-user-1", "crew", "", "", "", "", true, 100, 0)
            .unwrap();
        let channel = format!("3.{}..", group.id);
        // The creator (superadmin) may list the group channel.
        let (status, body) = send(port, "GET", &format!("/v2/channel/{channel}"), Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.get("messages").and_then(|v| v.as_array()).unwrap().len(), 0);
        // A non-member gets the oracle's group 400.
        let (status, body) = send(port, "GET", &format!("/v2/channel/{channel}"), Some(&carol), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Group not found."));
    }

    #[test]
    fn channel_list_dm_guard() {
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let carol = session_for(port, "user-9", "carol");
        // Steam sessions carry the provider-prefixed id, so the DM stream keys
        // on the prefixed spellings.
        seed(&server, "4.steam-user-1.steam-user-2.", 1);
        // A participant sees the DM with both wire ids filled.
        let (status, body) = send(port, "GET", "/v2/channel/4.steam-user-1.steam-user-2.", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let messages = body.get("messages").and_then(|v| v.as_array()).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].get("user_id_one").and_then(|v| v.as_str()), Some("steam-user-1"));
        assert_eq!(messages[0].get("user_id_two").and_then(|v| v.as_str()), Some("steam-user-2"));
        // The other participant also passes.
        let bob = session_for(port, "user-2", "bob");
        let (status, _) = send(port, "GET", "/v2/channel/4.steam-user-1.steam-user-2.", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        // An outsider gets the oracle's channel 400.
        let (status, body) = send(port, "GET", "/v2/channel/4.steam-user-1.steam-user-2.", Some(&carol), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Channel not found."));
    }
}