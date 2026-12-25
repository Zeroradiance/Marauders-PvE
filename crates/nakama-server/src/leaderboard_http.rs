//! The native leaderboard surface — the port of the oracle's
//! `api_leaderboard.go` handlers, at the grpc-gateway paths apigrpc.proto
//! declares:
//!
//! - `GET /v2/leaderboard/{leaderboard_id}` — `ListLeaderboardRecords` (main
//!   page + the `owner_ids` batch in `owner_records`, as the oracle's
//!   `LeaderboardRecordsList` returns both),
//! - `GET /v2/leaderboard/{leaderboard_id}/owner/{owner_id}` —
//!   `ListLeaderboardRecordsAroundOwner` (the haystack),
//! - `POST /v2/leaderboard/{leaderboard_id}` — `WriteLeaderboardRecord` (the
//!   gateway's `body: "record"` maps the HTTP body straight onto the record:
//!   `{score, subscore, metadata, operator}`; note the oracle binds POST
//!   only here, unlike tournaments which also bind PUT),
//! - `DELETE /v2/leaderboard/{leaderboard_id}` — `DeleteLeaderboardRecord`
//!   (the caller's own record).
//!
//! Like the oracle's API methods these are session-gated: no token, or an
//! unknown one, is a 401. Error statuses mirror the gateway's default gRPC
//! mapping: InvalidArgument → 400, NotFound → 404, PermissionDenied → 403,
//! with the oracle's own message texts.
//!
//! Documented divergences from the oracle:
//! - owner id parameters skip the oracle's uuid-format validation (house user
//!   ids are not uuids);
//! - cursors are the house's plain last-owner-id strings rather than the
//!   oracle's gob-encoded cursors, so the oracle's invalid-cursor 400s do not
//!   exist here (an unknown cursor pages to an empty result);
//! - the `expiry` override parameters on the listings are not carried (the
//!   store always works on the current iteration);
//! - replies are Nakama's protobuf-JSON shapes (`wire.rs`); records carry no `rank`;
//!   `rank_count` mirrors the oracle's owner-batch rank fill (the owner batch's length).

use std::net::TcpStream;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::http::{self, Request};
use crate::{wire, Server};

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// All occurrences of a repeated query key, each split on commas — the
/// gateway accepts both `?k=a&k=b` and `?k=a,b` for repeated string fields.
fn query_list(query: &str, key: &str) -> Vec<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(k, _)| *k == key)
        .flat_map(|(_, v)| v.split(',').map(str::to_string).filter(|s| !s.is_empty()))
        .collect()
}

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// Handle a request whose path starts with `/v2/leaderboard`; returns true
/// when the path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/v2/leaderboard") {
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
    let now = now_secs();
    let rest = req.path.strip_prefix("/v2/leaderboard").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", [id]) => list_records(stream, server, req, id, now),
        ("GET", [id, "owner", owner]) => records_around(stream, server, id, owner, req, now),
        ("POST", [id]) => {
            write_record(stream, server, req, id, &session.user_id, &session.username, now)
        }
        ("DELETE", [id]) => delete_record(stream, server, id, &session.user_id, now),
        _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
    }
    true
}

/// `ListLeaderboardRecords`: the oracle's limit rules — 1..1000 when given
/// (its message says 1000, unlike the tournaments' 100), and the default of 1
/// applies when no owner-ids batch is in play OR a cursor is present. With an
/// owner-ids batch and no cursor the oracle leaves the limit unset, which
/// skips the main page entirely (owner batch only).
fn list_records(stream: &mut TcpStream, server: &Server, req: &Request, id: &str, now: i64) {
    let owner_ids = query_list(&req.query, "owner_ids");
    // The oracle's uuid-format check ("One or more owner IDs are invalid.")
    // is skipped: house user ids are not uuids.
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    let (limit, main_page) = match query_num(&req.query, "limit") {
        Some(l) if !(1..=1000).contains(&l) => {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid limit - limit must be between 1 and 1000."}"#,
            );
            return;
        }
        Some(l) => (l as usize, true),
        None => {
            if owner_ids.is_empty() || !cursor.is_empty() {
                (1, true)
            } else {
                (0, false)
            }
        }
    };
    match server.leaderboards.leaderboard_records(id, &owner_ids, limit, cursor, now) {
        Ok((mut records, owner_records, next_cursor)) => {
            if !main_page {
                records = Vec::new();
            }
            http::respond(
                stream,
                200,
                &json!({
                    "records": wire::records(&records, id),
                    "owner_records": wire::records(&owner_records, id),
                    "next_cursor": next_cursor,
                    "prev_cursor": "",
                    "rank_count": owner_records.len(),
                })
                .to_string(),
            );
        }
        Err(_) => http::respond(stream, 404, r#"{"error":"Leaderboard not found."}"#),
    }
}

/// `ListLeaderboardRecordsAroundOwner`: the haystack window around the owner.
fn records_around(
    stream: &mut TcpStream,
    server: &Server,
    id: &str,
    owner: &str,
    req: &Request,
    now: i64,
) {
    let limit = match query_num(&req.query, "limit") {
        None => 1,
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
    if owner.is_empty() {
        http::respond(
            stream,
            400,
            r#"{"error":"Owner ID must be provided for a haystack query."}"#,
        );
        return;
    }
    // The oracle's uuid check ("Invalid owner ID provided.") is skipped.
    match server.leaderboards.leaderboard_records_around(id, owner, limit, now) {
        Ok(records) => http::respond(
            stream,
            200,
            &json!({
                "records": wire::records(&records, id),
                "owner_records": [],
                "next_cursor": "",
                "prev_cursor": "",
                "rank_count": 0,
            })
            .to_string(),
        ),
        Err(_) => http::respond(stream, 404, r#"{"error":"Leaderboard not found."}"#),
    }
}

/// `WriteLeaderboardRecord`: the metadata JSON gate, then the core write with
/// the oracle's error texts.
fn write_record(
    stream: &mut TcpStream,
    server: &Server,
    req: &Request,
    id: &str,
    user_id: &str,
    username: &str,
    now: i64,
) {
    // The gateway's `body: "record"` maps the body straight onto the record;
    // a missing/empty body leaves it nil in the oracle.
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    if body.is_null() {
        http::respond(
            stream,
            400,
            r#"{"error":"Invalid input, record score value is required."}"#,
        );
        return;
    }
    let metadata = body.get("metadata").and_then(|v| v.as_str()).unwrap_or("");
    if !metadata.is_empty() {
        let valid =
            serde_json::from_str::<Value>(metadata).is_ok() && metadata.trim_start().starts_with('{');
        if !valid {
            http::respond(
                stream,
                400,
                r#"{"error":"Metadata value must be JSON, if provided."}"#,
            );
            return;
        }
    }
    let score = wire::int64(body.get("score"));
    let subscore = wire::int64(body.get("subscore"));
    let operator = body.get("operator").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
    match server
        .leaderboards
        .leaderboard_write(id, user_id, username, score, subscore, metadata, operator, now)
    {
        Ok(rec) => http::respond(stream, 200, &wire::record(&rec, id).to_string()),
        Err(e) => {
            let (status, msg) = match e.as_str() {
                "leaderboard-not-found" => (404, "Leaderboard not found."),
                "authoritative" => (
                    403,
                    "Leaderboard only allows authoritative score submissions.",
                ),
                _ => (500, "Error writing score to leaderboard."),
            };
            http::respond(stream, status, &json!({"error": msg}).to_string());
        }
    }
}

/// `DeleteLeaderboardRecord`: the caller's own record; authoritative boards
/// refuse with the oracle's PermissionDenied text.
fn delete_record(stream: &mut TcpStream, server: &Server, id: &str, user_id: &str, now: i64) {
    match server.leaderboards.leaderboard_record_delete(id, user_id, now) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(e) => {
            let (status, msg) = match e.as_str() {
                "leaderboard-not-found" => (404, "Leaderboard not found."),
                "authoritative" => (
                    403,
                    "Leaderboard only allows authoritative score deletions.",
                ),
                _ => (500, "Error deleting score from leaderboard."),
            };
            http::respond(stream, status, &json!({"error": msg}).to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::http::spawn;
    use nakama_core::{Leaderboard, OP_NO_OVERRIDE, SORT_DESC};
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

    fn session_token_for(port: u16, id: &str) -> String {
        let (status, body) =
            send(port, "POST", "/v2/account/steam", None, &json!({"id": id}));
        assert_eq!(status, 200);
        body.get("token").and_then(|v| v.as_str()).unwrap().to_string()
    }

    fn session_token(port: u16) -> String {
        session_token_for(port, "user-1")
    }

    fn board(id: &str) -> Leaderboard {
        Leaderboard {
            id: id.into(),
            sort_order: SORT_DESC,
            operator: nakama_core::OP_BEST,
            metadata: String::new(),
            authoritative: false,
            reset_schedule: None,
            create_time: 0,
        }
    }

    #[test]
    fn leaderboard_surface_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/leaderboard/lb", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "POST", "/v2/leaderboard/lb", None, &json!({"score": 1}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "DELETE", "/v2/leaderboard/lb", None, &json!({}));
        assert_eq!(status, 401);
    }

    #[test]
    fn write_read_round_trip() {
        let (server, port) = booted();
        server.leaderboards.leaderboard_create(board("lb"), 1000).unwrap();
        let token = session_token(port); // steam-user-1
        // write a score (POST is the only binding)
        let (status, body) = send(
            port,
            "POST",
            "/v2/leaderboard/lb",
            Some(&token),
            &json!({"score": "42", "subscore": "1", "metadata": "{\"k\":1}"}),
        );
        assert_eq!(status, 200);
        assert_eq!((body["score"].as_str(), body["subscore"].as_str()), (Some("42"), Some("1")));
        assert_eq!(body["leaderboard_id"], "lb");
        assert!(body["create_time"].as_str().is_some_and(|t| t.ends_with('Z')), "{body}");
        assert_eq!(body.get("owner_id").and_then(|v| v.as_str()), Some("steam-user-1"));
        // the default page limit is 1 (the oracle's records default)
        let (status, body) = send(port, "GET", "/v2/leaderboard/lb", Some(&token), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(
            body.get("records").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(1)
        );
        // owner batch with no cursor and no limit: main page skipped, batch filled
        let (status, body) = send(
            port,
            "GET",
            "/v2/leaderboard/lb?owner_ids=steam-user-1",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 200);
        assert_eq!(
            body.get("owner_records").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(1)
        );
        assert_eq!(
            body.get("records").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(0)
        );
        // metadata must be JSON
        let (status, body) = send(
            port,
            "POST",
            "/v2/leaderboard/lb",
            Some(&token),
            &json!({"score": 1, "metadata": "not json"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Metadata value must be JSON, if provided.")
        );
        // limit guard (the oracle's 1000 message)
        let (status, body) = send(
            port,
            "GET",
            "/v2/leaderboard/lb?limit=0",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 1000.")
        );
        // unknown leaderboard
        let (status, body) = send(port, "GET", "/v2/leaderboard/ghost", Some(&token), &json!({}));
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Leaderboard not found.")
        );
    }

    #[test]
    fn delete_and_authoritative_gates() {
        let (server, port) = booted();
        let token = session_token(port);
        let mut a = board("auth");
        a.authoritative = true;
        server.leaderboards.leaderboard_create(a, 1000).unwrap();
        // unknown board deletes 404
        let (status, body) =
            send(port, "DELETE", "/v2/leaderboard/ghost", Some(&token), &json!({}));
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Leaderboard not found.")
        );
        // authoritative board: write + delete refused
        let (status, body) = send(
            port,
            "POST",
            "/v2/leaderboard/auth",
            Some(&token),
            &json!({"score": 5}),
        );
        assert_eq!(status, 403);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Leaderboard only allows authoritative score submissions.")
        );
        let (status, body) =
            send(port, "DELETE", "/v2/leaderboard/auth", Some(&token), &json!({}));
        assert_eq!(status, 403);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Leaderboard only allows authoritative score deletions.")
        );
        // invalid operator override → the oracle's Internal text
        server.leaderboards.leaderboard_create(board("open"), 1000).unwrap();
        let (status, body) = send(
            port,
            "POST",
            "/v2/leaderboard/open",
            Some(&token),
            &json!({"score": 5, "operator": 9}),
        );
        assert_eq!(status, 500);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Error writing score to leaderboard.")
        );
    }

    #[test]
    fn around_owner_haystack() {
        let (server, port) = booted();
        let token = session_token(port);
        server.leaderboards.leaderboard_create(board("hay"), 1000).unwrap();
        // seed three owners' records directly through the store
        for (u, s) in [("user-1", 10), ("user-2", 20), ("user-3", 30)] {
            server
                .leaderboards
                .leaderboard_write("hay", u, "", s, 0, "", OP_NO_OVERRIDE, 1000)
                .unwrap();
        }
        let (status, body) = send(
            port,
            "GET",
            "/v2/leaderboard/hay/owner/user-2?limit=10",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 200);
        let recs = body.get("records").and_then(|v| v.as_array()).unwrap();
        // desc order user-3, user-2, user-1; the window around user-2 within 10 is all three
        assert_eq!(recs.len(), 3);
        // unknown board → 404
        let (status, body) = send(
            port,
            "GET",
            "/v2/leaderboard/ghost/owner/user-1",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Leaderboard not found.")
        );
        // limit guard (the haystack's 100 message)
        let (status, body) = send(
            port,
            "GET",
            "/v2/leaderboard/hay/owner/user-2?limit=0",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
    }
}