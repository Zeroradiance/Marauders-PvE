//! The native tournament surface — the port of the oracle's
//! `api_tournament.go` handlers, at the grpc-gateway paths apigrpc.proto
//! declares:
//!
//! - `GET /v2/tournament` — `ListTournaments` (category window, start-time
//!   window, limit + cursor),
//! - `GET /v2/tournament/{tournament_id}` — `ListTournamentRecords` (main
//!   page + the `owner_ids` batch in `owner_records`, as the oracle's
//!   `LeaderboardRecordsList` returns both),
//! - `GET /v2/tournament/{tournament_id}/owner/{owner_id}` —
//!   `ListTournamentRecordsAroundOwner` (the haystack),
//! - `PUT|POST /v2/tournament/{tournament_id}` — `WriteTournamentRecord`
//!   (the gateway's `body: "record"` maps the HTTP body straight onto the
//!   record: `{score, subscore, metadata, operator}`),
//! - `POST /v2/tournament/{tournament_id}/join` — `JoinTournament`,
//! - `DELETE /v2/tournament/{tournament_id}` — `DeleteTournamentRecord`
//!   (the caller's own record for the current iteration).
//!
//! Like the oracle's API methods these are session-gated: no token, or an
//! unknown one, is a 401. Error statuses mirror the gateway's default gRPC
//! mapping: InvalidArgument → 400, NotFound → 404, PermissionDenied → 403,
//! FailedPrecondition → 400, with the oracle's own message texts.
//!
//! Documented divergences from the oracle:
//! - owner id parameters skip the oracle's uuid-format validation (house user
//!   ids are not uuids);
//! - cursors are the house's plain last-seen-id/owner strings rather than the
//!   oracle's gob-encoded cursors, so the oracle's invalid-cursor 400s and
//!   cursor/window mismatch checks do not exist here (an unknown cursor pages
//!   to an empty result);
//! - the `expiry` override parameters on the records/haystack listings are not
//!   carried (the store always works on the current iteration);
//! - the oracle's `endTime = 0` sentinel ("only tournaments with no end time")
//!   is not expressible in the store's window and behaves as "no end filter";
//! - replies are Nakama's protobuf-JSON shapes (`wire.rs`); records carry no `rank`;
//!   `rank_count` mirrors the oracle's owner-batch rank fill (the owner batch's length,
//!   0 without owner ids).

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

/// Handle a request whose path starts with `/v2/tournament`; returns true
/// when the path was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/v2/tournament") {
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
    let rest = req.path.strip_prefix("/v2/tournament").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", []) => list_tournaments(stream, server, req, now),
        ("GET", [id]) => list_records(stream, server, req, id, now),
        ("GET", [id, "owner", owner]) => records_around(stream, server, id, owner, req, now),
        ("PUT", [id]) | ("POST", [id]) => {
            write_record(stream, server, req, id, &session.user_id, &session.username, now)
        }
        ("POST", [id, "join"]) => join(stream, server, id, &session.user_id, &session.username, now),
        ("DELETE", [id]) => delete_record(stream, server, id, &session.user_id, now),
        _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
    }
    true
}

/// `ListTournaments`: the oracle's defaults (category window [0, 127], the
/// -1 start/end-time sentinels, limit 100) and its validation texts.
fn list_tournaments(stream: &mut TcpStream, server: &Server, req: &Request, now: i64) {
    let category_start = query_num(&req.query, "category_start").unwrap_or(0);
    let category_end = query_num(&req.query, "category_end").unwrap_or(127);
    if category_end >= 128 {
        http::respond(
            stream,
            400,
            r#"{"error":"Tournament category end must be >=0 and <128."}"#,
        );
        return;
    }
    if category_end < category_start {
        http::respond(
            stream,
            400,
            r#"{"error":"Tournament category end must be greater than category start."}"#,
        );
        return;
    }
    let start_time = query_num(&req.query, "start_time").unwrap_or(-1);
    let end_time = query_num(&req.query, "end_time").unwrap_or(-1);
    if end_time != 0 && end_time < start_time {
        http::respond(
            stream,
            400,
            r#"{"error":"Tournament end time must be greater than start time."}"#,
        );
        return;
    }
    // The oracle's -1 sentinels mean "no window bound"; the store uses 0.
    let start_after = if start_time < 0 { 0 } else { start_time };
    let start_before = if end_time < 0 { 0 } else { end_time };
    let limit = match query_num(&req.query, "limit") {
        None => 100,
        Some(l) if !(1..=100).contains(&l) => {
            http::respond(stream, 400, r#"{"error":"Limit must be between 1 and 100."}"#);
            return;
        }
        Some(l) => l as usize,
    };
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    let (tournaments, next_cursor) = server.core.tournament_list(
        category_start as u32,
        category_end as u32,
        start_after,
        start_before,
        limit,
        cursor,
        now,
    );
    http::respond(
        stream,
        200,
        &json!({"tournaments": tournaments.iter().map(wire::tournament).collect::<Vec<_>>(), "cursor": next_cursor}).to_string(),
    );
}

/// `ListTournamentRecords`: limit validation (default 10 when absent and no
/// owner-ids-with-cursor batch is in play), the main page, and the owner batch
/// in `owner_records`.
fn list_records(stream: &mut TcpStream, server: &Server, req: &Request, id: &str, now: i64) {
    let owner_ids = query_list(&req.query, "owner_ids");
    // The oracle's uuid-format check ("One or more owner IDs are invalid.")
    // is skipped: house user ids are not uuids.
    let limit = match query_num(&req.query, "limit") {
        None => {
            let has_cursor = !http::query_param(&req.query, "cursor").unwrap_or("").is_empty();
            if owner_ids.is_empty() || !has_cursor {
                10
            } else {
                0
            }
        }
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
    let (records, next_cursor) =
        match server.core.tournament_records(id, &[], limit, cursor, now) {
            Ok(pair) => pair,
            Err(e) => return respond_records_err(stream, &e),
        };
    // The oracle fills `owner_records` with the requested owners' batch (its
    // own limit-less query) alongside the unfiltered main page.
    let owner_records = if owner_ids.is_empty() {
        Vec::new()
    } else {
        match server.core.tournament_records(id, &owner_ids, 0, "", now) {
            Ok((recs, _)) => recs,
            Err(e) => return respond_records_err(stream, &e),
        }
    };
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

fn respond_records_err(stream: &mut TcpStream, e: &str) {
    match e {
        "tournament-not-found" => {
            http::respond(stream, 404, r#"{"error":"Tournament not found."}"#)
        }
        "outside-duration" => http::respond(stream, 404, r#"{"error":"Tournament has ended."}"#),
        _ => http::respond(
            stream,
            500,
            r#"{"error":"Error listing records from tournament."}"#,
        ),
    }
}

/// `ListTournamentRecordsAroundOwner`: the haystack window around the owner.
fn records_around(
    stream: &mut TcpStream,
    server: &Server,
    id: &str,
    owner: &str,
    req: &Request,
    now: i64,
) {
    let limit = match query_num(&req.query, "limit") {
        None => 100,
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
    match server.core.tournament_records_around(id, owner, limit, now) {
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
        Err(_) => http::respond(stream, 404, r#"{"error":"Tournament not found."}"#),
    }
}

/// `WriteTournamentRecord`: the API-level pre-checks (found, not ended), the
/// metadata JSON gate, then the core write with the oracle's error texts.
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
        let valid = serde_json::from_str::<Value>(metadata).is_ok()
            && metadata.trim_start().starts_with('{');
        if !valid {
            http::respond(
                stream,
                400,
                r#"{"error":"Metadata value must be JSON, if provided."}"#,
            );
            return;
        }
    }
    let Some(t) = server.core.tournament_get(&[id.to_string()], now).first().cloned() else {
        http::respond(stream, 404, r#"{"error":"Tournament not found."}"#);
        return;
    };
    if let Some(end) = t.end_time {
        if end <= now {
            http::respond(
                stream,
                404,
                r#"{"error":"Tournament not found or has ended."}"#,
            );
            return;
        }
    }
    let score = wire::int64(body.get("score"));
    let subscore = wire::int64(body.get("subscore"));
    let operator = body.get("operator").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
    match server.core.tournament_write(id, user_id, username, score, subscore, metadata, operator, now)
    {
        Ok(rec) => http::respond(stream, 200, &wire::record(&rec, id).to_string()),
        Err(e) => {
            let (status, msg) = match e.as_str() {
                "max-size-reached" => (400, "Tournament has reached max size."),
                "authoritative" => (
                    403,
                    "Tournament only allows authoritative score submissions.",
                ),
                "write-max-num-score-reached" => (
                    400,
                    "Reached allowed max number of score attempts.",
                ),
                "write-join-required" => (
                    400,
                    "Must join tournament before attempting to write value.",
                ),
                "outside-duration" => (
                    400,
                    "Tournament is not active and cannot accept new scores.",
                ),
                "tournament-not-found" => (404, "Tournament not found."),
                _ => (500, "Error writing score to tournament."),
            };
            http::respond(stream, status, &json!({"error": msg}).to_string());
        }
    }
}

/// `JoinTournament`: the oracle's join errors and texts.
fn join(
    stream: &mut TcpStream,
    server: &Server,
    id: &str,
    user_id: &str,
    username: &str,
    now: i64,
) {
    match server.core.tournament_join(id, user_id, username, now) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(e) => {
            let (status, msg) = match e.as_str() {
                "tournament-not-found" => (404, "Tournament not found."),
                "max-size-reached" => (
                    400,
                    "Tournament cannot be joined as it has reached its max size.",
                ),
                "outside-duration" => (
                    400,
                    "Tournament is not active and cannot accept new joins.",
                ),
                _ => (500, "Error while trying to join tournament."),
            };
            http::respond(stream, status, &json!({"error": msg}).to_string());
        }
    }
}

/// `DeleteTournamentRecord`: the caller's own record; authoritative
/// tournaments refuse with the oracle's PermissionDenied text.
fn delete_record(stream: &mut TcpStream, server: &Server, id: &str, user_id: &str, now: i64) {
    match server.core.tournament_record_delete(id, user_id, now) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(e) => {
            let (status, msg) = match e.as_str() {
                "tournament-not-found" => (404, "Tournament not found."),
                "authoritative" => (
                    403,
                    "Tournament only allows authoritative score deletions.",
                ),
                _ => (500, "Error deleting score from tournament."),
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
    use nakama_core::Tournament;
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

    fn tournament(id: &str) -> Tournament {
        Tournament {
            id: id.into(),
            title: "cup".into(),
            description: String::new(),
            category: 1,
            sort_order: nakama_core::SORT_DESC,
            operator: nakama_core::OP_BEST,
            size: 0,
            max_size: 0,
            max_num_score: 0,
            start_time: 0,
            end_time: 0,
            duration: 1000,
            reset_schedule: None,
            metadata: String::new(),
            authoritative: false,
            join_required: false,
            create_time: 0,
        }
    }

    #[test]
    fn tournament_surface_requires_session() {
        let (_s, port) = booted();
        let (status, _) = send(port, "GET", "/v2/tournament", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "POST", "/v2/tournament/t1/join", None, &json!({}));
        assert_eq!(status, 401);
        let (status, _) = send(port, "DELETE", "/v2/tournament/t1", None, &json!({}));
        assert_eq!(status, 401);
    }

    #[test]
    fn list_validates_like_the_oracle() {
        let (server, port) = booted();
        let token = session_token(port);
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament?category_end=200",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament category end must be >=0 and <128.")
        );
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament?category_start=5&category_end=4",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament category end must be greater than category start.")
        );
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament?start_time=100&end_time=50",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament end time must be greater than start time.")
        );
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament?limit=0",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Limit must be between 1 and 100.")
        );
        // a real listing
        let now = now_secs();
        let mut t = tournament("cup");
        t.start_time = now - 60;
        server.core.tournament_create(t, now).unwrap();
        let (status, body) = send(port, "GET", "/v2/tournament", Some(&token), &json!({}));
        assert_eq!(status, 200);
        let tournaments = body.get("tournaments").and_then(|v| v.as_array()).unwrap();
        for t in tournaments {
            for name in ["create_time", "start_time", "end_time"] {
                assert!(t[name].is_null() || t[name].is_string(), "{name} in {t}");
            }
        }
        assert_eq!(tournaments.len(), 1);
        assert_eq!(tournaments[0].get("id").and_then(|v| v.as_str()), Some("cup"));
    }

    #[test]
    fn join_write_records_delete_flow() {
        let (server, port) = booted();
        let token = session_token(port); // user-1
        let now = now_secs();
        let mut t = tournament("live");
        t.join_required = true;
        t.max_size = 1;
        t.start_time = now - 60;
        server.core.tournament_create(t, now).unwrap();

        // join (the only slot), then write a score
        let (status, _) =
            send(port, "POST", "/v2/tournament/live/join", Some(&token), &json!({}));
        assert_eq!(status, 200);
        let (status, body) = send(
            port,
            "PUT",
            "/v2/tournament/live",
            Some(&token),
            &json!({"score": 42, "subscore": 1, "metadata": "{\"k\":1}"}),
        );
        assert_eq!(status, 200);
        assert_eq!(body["score"].as_str(), Some("42"));
        assert!(body["update_time"].as_str().is_some_and(|t| t.ends_with('Z')), "{body}");

        // records page + owner batch (the main page is still returned)
        let (status, body) =
            send(port, "GET", "/v2/tournament/live", Some(&token), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(
            body.get("records").and_then(|v| v.as_array()).map(|a| a.len()),
            Some(1)
        );
        // The offline steam auth keys accounts as "steam-<id>", so the session
        // user's record is owned by "steam-user-1".
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament/live?owner_ids=steam-user-1",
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
            Some(1)
        );

        // max size: a second joiner is rejected
        let token2 = session_token_for(port, "user-2");
        let (status, body) = send(
            port,
            "POST",
            "/v2/tournament/live/join",
            Some(&token2),
            &json!({}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament cannot be joined as it has reached its max size.")
        );
        // unknown tournament joins 404
        let (status, body) = send(
            port,
            "POST",
            "/v2/tournament/ghost/join",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament not found.")
        );

        // metadata must be JSON
        let (status, body) = send(
            port,
            "PUT",
            "/v2/tournament/live",
            Some(&token),
            &json!({"score": 1, "metadata": "not json"}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Metadata value must be JSON, if provided.")
        );

        // delete own record, then the freed slot takes a new joiner
        let (status, _) = send(port, "DELETE", "/v2/tournament/live", Some(&token), &json!({}));
        assert_eq!(status, 200);
        let (status, _) = send(
            port,
            "POST",
            "/v2/tournament/live/join",
            Some(&token2),
            &json!({}),
        );
        assert_eq!(status, 200);
    }

    #[test]
    fn ended_and_authoritative_gates() {
        let (server, port) = booted();
        let token = session_token(port);
        let now = now_secs();
        // ended tournament: the API-level pre-check answers before the core write
        let mut t = tournament("done");
        t.start_time = now - 200;
        t.end_time = now - 100;
        server.core.tournament_create(t, now - 200).unwrap();
        let (status, body) = send(
            port,
            "PUT",
            "/v2/tournament/done",
            Some(&token),
            &json!({"score": 5}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament not found or has ended.")
        );
        // records of an ended tournament
        let (status, body) = send(port, "GET", "/v2/tournament/done", Some(&token), &json!({}));
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament has ended.")
        );

        // authoritative tournament: write + delete are refused
        let mut a = tournament("auth");
        a.authoritative = true;
        a.start_time = now - 60;
        server.core.tournament_create(a, now).unwrap();
        let (status, body) = send(
            port,
            "PUT",
            "/v2/tournament/auth",
            Some(&token),
            &json!({"score": 5}),
        );
        assert_eq!(status, 403);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament only allows authoritative score submissions.")
        );
        let (status, body) =
            send(port, "DELETE", "/v2/tournament/auth", Some(&token), &json!({}));
        assert_eq!(status, 403);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament only allows authoritative score deletions.")
        );
    }

    #[test]
    fn around_owner_haystack() {
        let (server, port) = booted();
        let token = session_token(port);
        let now = now_secs();
        let mut t = tournament("hay");
        t.start_time = now - 60;
        server.core.tournament_create(t, now).unwrap();
        // seed three owners' records directly through the store
        for (u, s) in [("user-1", 10), ("user-2", 20), ("user-3", 30)] {
            server
                .core
                .tournament_write("hay", u, "", s, 0, "", nakama_core::OP_NO_OVERRIDE, now)
                .unwrap();
        }
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament/hay/owner/user-2",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 200);
        let recs = body.get("records").and_then(|v| v.as_array()).unwrap();
        // desc order user-3, user-2, user-1; the window around user-2 is all three
        assert_eq!(recs.len(), 3);
        // unknown tournament → 404
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament/ghost/owner/user-1",
            Some(&token),
            &json!({}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Tournament not found.")
        );
        // limit guard
        let (status, body) = send(
            port,
            "GET",
            "/v2/tournament/hay/owner/user-2?limit=0",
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