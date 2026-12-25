//! The native storage surface — the port of the oracle's `api_storage.go`
//! handlers at their grpc-gateway paths:
//!
//! - `PUT /v2/storage` — `WriteStorageObjects` (`{objects: [...]}` body; the
//!   oracle's collection/key/value guards + the JSON-object value check),
//! - `POST /v2/storage` — `ReadStorageObjects` (`{object_ids: [...]}` body),
//! - `PUT /v2/storage/delete` — `DeleteStorageObjects` (`{object_ids: [...]}`),
//! - `GET /v2/storage/{collection}` and `GET /v2/storage/{collection}/{user_id}`
//!   — `ListStorageObjects` (the oracle's two route patterns; `user_id` from the
//!   path or the query, plus `limit`/`cursor`).
//!
//! The surface rides the house's `nakama-storage` `StorageService`, which already
//! mirrors the oracle's `storageWriteObjects` / `storageDeleteObjects` cores
//! (deadlock-free batch order, the three OCC version cases, the write-permission
//! check for non-authoritative ops). The four RPCs are session-gated like the
//! oracle's API methods (they fall to the interceptor's default full-user-auth
//! branch): no token, or an unknown one, is a 401. Client writes/deletes run
//! non-authoritative, so they respect the stored write permission.
//!
//! Error statuses mirror the gateway's default gRPC mapping with the oracle's
//! texts: a write rejection (OCC version mismatch → FailedPrecondition, or
//! write-permission denial → InvalidArgument) is a 400 "Storage write rejected.";
//! a delete rejection (not-found / version / permission — the oracle's single
//! InvalidArgument case) is a 400 "Storage delete rejected."; the list limit
//! guard and a malformed cursor are 400s.
//!
//! Documented divergences from the oracle:
//! - the house's `StorageObject` models permissions as two-level booleans
//!   (`permission_read`/`permission_write`: true = public, false = owner-only),
//!   not the oracle's ints (`read` 0/1/2, `write` 0/1). The oracle's `read = 0`
//!   ("no one may read") is therefore not representable — it collapses with
//!   `read = 1` (owner-only). The oracle's int-range write guards (read 0..2,
//!   write 0..1) do not apply to the house's boolean wire format;
//! - the house's auth store keys accounts by seq-string id, so the oracle's
//!   `user_id` uuid validation on list/read ("Invalid user ID - make sure user
//!   ID is a valid UUID.") is skipped — an unknown id simply matches no object;
//! - the write `value` is accepted as either a JSON object (the house's wire
//!   format) or a JSON-encoded string (the oracle's `string` field), and must
//!   parse to a JSON object either way ("Value must be a JSON object.");
//! - list/read responses inject `user_id` into each object (the oracle's
//!   `StorageObject` carries it; the house's does not, the owner living in the
//!   backend key), and wire keys follow the house's snake_case convention;
//! - `ListStorageObjects`' cross-user branch (`user_id` unset) scans every stored
//!   object and filters by collection — the house's KV backend has no
//!   collection-scoped cross-user index (the oracle's `WHERE collection = $1`
//!   does);
//! - the list cursor is a base64url(JSON) `{user_id, key}` keyset over
//!   `(user_id, key)` order — the oracle's is a gob-encoded `(read, key,
//!   user_id)` cursor over `(read, key, user_id)` order;
//! - write/delete rejection bodies carry the oracle's status message; the house
//!   does not reproduce the oracle's underlying error strings (its error enums
//!   carry no message).

use std::net::TcpStream;

use serde_json::{json, Value};

use nakama_protocol::StorageObject;
use nakama_storage::{StorageDeleteError, StorageOpDelete, StorageOpWrite, StorageWriteError};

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

/// The list cursor: base64url(JSON) `{user_id, key}`.
fn encode_cursor(user_id: &str, key: &str) -> String {
    b64url_encode(json!({"user_id": user_id, "key": key}).to_string().as_bytes())
}

fn decode_cursor(cursor: &str) -> Option<(String, String)> {
    let bytes = b64url_decode(cursor)?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    let user_id = v.get("user_id")?.as_str()?.to_string();
    let key = v.get("key")?.as_str()?.to_string();
    Some((user_id, key))
}

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// Serialize a stored object for a response, injecting the owner `user_id` the
/// house's `StorageObject` does not carry.
fn object_with_owner(obj: &StorageObject, owner: &str) -> Value {
    // Nakama's wire shapes (api.StorageObject), not the store's own: the game's
    // client refuses the whole reply over any one of them.
    let value = match &obj.value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let mut v = json!({
        "collection": obj.collection,
        "key": obj.key,
        "user_id": owner,
        "value": value,
        "version": obj.version,
        "create_time": nakama_protocol::rfc3339(obj.create_time),
        "update_time": nakama_protocol::rfc3339(obj.update_time),
    });
    // Read: 2 everyone, 1 the owner. Write: 1 the owner, 0 nobody.
    if let Some(public) = obj.permission_read {
        v["permission_read"] = json!(if public { 2 } else { 1 });
    }
    if let Some(writable) = obj.permission_write {
        v["permission_write"] = json!(i32::from(writable));
    }
    v
}


/// Handle a request whose path is a storage route; returns true when the path
/// was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/v2/storage") {
        return false;
    }
    // All four RPCs run behind the session interceptor's default branch; mirror
    // the gate: no token or an unknown one is a 401.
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

    let rest = req.path.strip_prefix("/v2/storage").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("PUT", []) => write(stream, server, req, &session),
        ("POST", []) => read(stream, server, req, &session),
        ("PUT", ["delete"]) => delete(stream, server, req, &session),
        ("GET", [collection]) => list(stream, server, req, &session, collection, None),
        ("GET", [collection, user_id]) => list(stream, server, req, &session, collection, Some(user_id)),
        _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
    }
    true
}

/// The write `value`: accepted as a JSON object or a JSON-encoded string, and
/// required to parse to a JSON object (the oracle's `byteBracket` check).
fn parse_value(obj: &Value) -> Result<Value, ()> {
    match obj.get("value") {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok().filter(|v| v.is_object()).ok_or(()),
        Some(v) if v.is_object() => Ok(v.clone()),
        _ => Err(()),
    }
}

/// `WriteStorageObjects`: the oracle's guards, then the store's non-authoritative
/// batch write (which respects the stored write permission + OCC).
fn write(stream: &mut TcpStream, server: &Server, req: &Request, session: &nakama_protocol::Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let objects = body.get("objects").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if objects.is_empty() {
        http::respond(stream, 200, r#"{"acks":[]}"#);
        return;
    }
    let mut ops = Vec::new();
    for obj in &objects {
        let collection = obj.get("collection").and_then(|v| v.as_str()).unwrap_or("");
        let key = obj.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if collection.is_empty() || key.is_empty() {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid collection or key value supplied. They must be set."}"#,
            );
            return;
        }
        let value = match parse_value(obj) {
            Ok(v) => v,
            Err(()) => {
                http::respond(stream, 400, r#"{"error":"Value must be a JSON object."}"#);
                return;
            }
        };
        ops.push(StorageOpWrite {
            owner_id: session.user_id.clone(),
            collection: collection.to_string(),
            key: key.to_string(),
            value,
            version: obj.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            permission_read: obj.get("permission_read").and_then(|v| v.as_bool()),
            permission_write: obj.get("permission_write").and_then(|v| v.as_bool()),
        });
    }
    let save = &server.config.save_state_path;
    let mut refused = Vec::new();
    if !save.is_empty() && session.user_id == format!("steam-{}", server.config.host_steam_id) {
        refused = crate::raid::Raid::new(std::path::Path::new(save)).writes(&mut ops);
    }
    match server.storage.write_objects(&ops, false) {
        Ok(acks) => {
            let mut acks_json: Vec<Value> = acks
                .iter()
                .map(|a| {
                    json!({
                        "collection": a.collection,
                        "key": a.key,
                        "user_id": a.user_id,
                        "version": a.version,
                        "create_time": nakama_protocol::rfc3339(a.create_time),
                        "update_time": nakama_protocol::rfc3339(a.update_time),
                    })
                })
                .collect();
            // the game is told a refused item was written, so it carries on
            let now = nakama_protocol::rfc3339(
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
            );
            acks_json.extend(refused.iter().map(|op| {
                json!({"collection": op.collection, "key": op.key, "user_id": op.owner_id,
                       "version": format!("{:032x}", rand::random::<u128>()), "create_time": now, "update_time": now})
            }));
            http::respond(stream, 200, &json!({"acks": acks_json}).to_string());
        }
        // OCC version mismatch (FailedPrecondition) or write-permission denial
        // (InvalidArgument) — both a 400 with the oracle's status message.
        Err(StorageWriteError::VersionRejected) | Err(StorageWriteError::PermissionRejected) => {
            http::respond(stream, 400, r#"{"error":"Storage write rejected."}"#)
        }
    }
}

/// `ReadStorageObjects`: the oracle's collection/key guards, then the per-object
/// read with the read-permission filter (public, or owner-only for the caller).
fn read(stream: &mut TcpStream, server: &Server, req: &Request, session: &nakama_protocol::Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let object_ids = body.get("object_ids").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if object_ids.is_empty() {
        http::respond(stream, 200, r#"{"objects":[]}"#);
        return;
    }
    let caller = &session.user_id;
    let mut objects = Vec::new();
    for id in &object_ids {
        let collection = id.get("collection").and_then(|v| v.as_str()).unwrap_or("");
        let key = id.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if collection.is_empty() || key.is_empty() {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid collection or key value supplied. They must be set."}"#,
            );
            return;
        }
        // An empty/absent user_id means the caller's own data.
        let owner = id
            .get("user_id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(caller);
        if let Some(obj) = server.storage.read(owner, collection, key) {
            // The oracle's `(read = 2 or (read = 1 and user_id = caller))`: public
            // objects, or owner-only objects the caller owns.
            let readable = obj.permission_read.unwrap_or(true) || owner == caller;
            if readable {
                objects.push(object_with_owner(&obj, owner));
            }
        }
    }
    http::respond(stream, 200, &json!({"objects": objects}).to_string());
}

/// `DeleteStorageObjects`: the oracle's collection/key guards, then the store's
/// non-authoritative batch delete (which respects the write permission + OCC).
fn delete(stream: &mut TcpStream, server: &Server, req: &Request, session: &nakama_protocol::Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let object_ids = body.get("object_ids").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if object_ids.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let mut ops = Vec::new();
    for id in &object_ids {
        let collection = id.get("collection").and_then(|v| v.as_str()).unwrap_or("");
        let key = id.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if collection.is_empty() || key.is_empty() {
            http::respond(
                stream,
                400,
                r#"{"error":"Invalid collection or key value supplied. They must be set."}"#,
            );
            return;
        }
        ops.push(StorageOpDelete {
            owner_id: session.user_id.clone(),
            collection: collection.to_string(),
            key: key.to_string(),
            version: id.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        });
    }
    match server.storage.delete_objects(&ops, false) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(StorageDeleteError::Rejected) => {
            http::respond(stream, 400, r#"{"error":"Storage delete rejected."}"#)
        }
    }
}

/// `ListStorageObjects`: the oracle's limit guard + caller/owner branches, the
/// read-permission filter, then keyset cursor pagination.
#[allow(clippy::too_many_arguments)]
fn list(
    stream: &mut TcpStream,
    server: &Server,
    req: &Request,
    session: &nakama_protocol::Session,
    collection: &str,
    user_id_path: Option<&str>,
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
    // user_id from the path segment or the query param; empty means unset.
    let user_id = user_id_path
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| http::query_param(&req.query, "user_id").filter(|s| !s.is_empty()).map(String::from));
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");

    let caller = &session.user_id;
    // The oracle's branches: no owner → public objects across all users; owner is
    // the caller → all of the caller's own; owner is someone else → their public
    // objects.
    let mut candidates: Vec<(String, StorageObject)> = match &user_id {
        None => server
            .storage
            .list_all("")
            .into_iter()
            .filter(|(_, o)| o.collection == collection)
            .filter(|(owner, o)| o.permission_read.unwrap_or(true) || owner == caller)
            .collect(),
        Some(uid) if uid == caller => server
            .storage
            .list(uid, collection)
            .into_iter()
            .map(|o| (uid.clone(), o))
            .collect(),
        Some(uid) => server
            .storage
            .list(uid, collection)
            .into_iter()
            .filter(|o| o.permission_read.unwrap_or(true))
            .map(|o| (uid.clone(), o))
            .collect(),
    };
    // Keyset order (user_id, key): the oracle orders by (read, key, user_id), a documented divergence.
    // The stash goes containers first (see `stash::depths`), and its cursor's key is then "depth/key".
    let stash = collection == "inventory";
    let depth = if stash {
        crate::stash::depths(candidates.iter().map(|(_, o)| (o.key.as_str(), &o.value)))
    } else {
        Default::default()
    };
    let rank = |key: &str| depth.get(key).copied().unwrap_or(0);
    candidates.sort_by(|a, b| (rank(&a.1.key), &a.0, &a.1.key).cmp(&(rank(&b.1.key), &b.0, &b.1.key)));
    if !cursor.is_empty() {
        let after = decode_cursor(cursor).and_then(|(cu, ck)| {
            if !stash {
                return Some((0, cu, ck));
            }
            let (d, k) = ck.split_once('/')?;
            Some((d.parse().ok()?, cu, k.to_string()))
        });
        match after {
            Some((cd, cu, ck)) => candidates
                .retain(|(u, o)| (rank(&o.key), u.as_str(), o.key.as_str()) > (cd, cu.as_str(), ck.as_str())),
            None => {
                http::respond(stream, 400, r#"{"error":"Malformed cursor was used."}"#);
                return;
            }
        }
    }
    let has_more = candidates.len() > limit;
    let page: Vec<(String, StorageObject)> = candidates.into_iter().take(limit).collect();
    let next_cursor = if has_more {
        let (u, o) = page.last().expect("page non-empty when has_more");
        if stash {
            encode_cursor(u, &format!("{}/{}", rank(&o.key), o.key))
        } else {
            encode_cursor(u, &o.key)
        }
    } else {
        String::new()
    };
    let objects: Vec<Value> = page.iter().map(|(u, o)| object_with_owner(o, u)).collect();
    http::respond(stream, 200, &json!({"objects": objects, "cursor": next_cursor}).to_string());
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
    fn storage_requires_session() {
        let (_s, port) = booted();
        for (method, path) in [
            ("PUT", "/v2/storage"),
            ("POST", "/v2/storage"),
            ("PUT", "/v2/storage/delete"),
            ("GET", "/v2/storage/inv"),
            ("GET", "/v2/storage/inv/steam-user-1"),
        ] {
            let (status, _) = send(port, method, path, None, &json!({}));
            assert_eq!(status, 401, "{method} {path}");
        }
    }

    /// The game's Nakama client reads replies as protobuf JSON: a `value` that is
    /// not a string, a numeric time or a true/false permission makes it drop the
    /// whole reply (money, stash and worn gear then never load).
    #[test]
    fn replies_use_the_shapes_the_game_can_parse() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let (_, written) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "playerstats", "key": "cash",
                                 "value": "{\"value\":\"52743\"}", "permission_read": true,
                                 "permission_write": false}]}),
        );
        let (_, listed) = send(port, "GET", "/v2/storage/playerstats?limit=100&user_id=", Some(&alice), &Value::Null);
        let (_, read) = send(
            port,
            "POST",
            "/v2/storage",
            Some(&alice),
            &json!({"object_ids": [{"collection": "playerstats", "key": "cash"}]}),
        );
        let time = |v: &Value| {
            let t = v.as_str().expect("time is a string");
            assert_eq!(t.len(), "2026-12-25T00:00:00Z".len(), "{t}");
            assert!(t.ends_with('Z') && &t[10..11] == "T" && t > "2026", "{t}");
        };
        for reply in [&listed, &read] {
            let o = &reply["objects"][0];
            let value = o["value"].as_str().expect("value is a string");
            assert_eq!(serde_json::from_str::<Value>(value).unwrap(), json!({"value": "52743"}));
            assert_eq!((o["permission_read"].as_i64(), o["permission_write"].as_i64()), (Some(2), Some(0)));
            time(&o["create_time"]);
            time(&o["update_time"]);
        }
        time(&written["acks"][0]["create_time"]);
        time(&written["acks"][0]["update_time"]);
    }

    /// `public` is a collection like any other (the game looks its titleNews, titleVersion and
    /// permMessage up by key); the player's own objects are not part of it.
    #[test]
    fn public_is_a_collection_not_every_object() {
        let file = std::env::temp_dir().join(format!("nakama-public-{}.json", std::process::id()));
        std::fs::write(
            &file,
            json!({"user": {}, "storage": {
                "public": {"titleNews": {"value": "{\"value\":\"a!DEL!b\"}",
                    "permission_read": 2, "permission_write": 0}},
                "playerstats": {"cash": {"value": "{\"value\":\"7\"}", "permission_read": 1}}}})
            .to_string(),
        )
        .unwrap();
        let (server, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        server.storage.bind_save("steam-user-1", &file);
        let (_, listed) = send(port, "GET", "/v2/storage/public?limit=100&user_id=", Some(&alice), &Value::Null);
        let keys: Vec<&str> = listed["objects"].as_array().unwrap().iter().map(|o| o["key"].as_str().unwrap()).collect();
        assert_eq!(keys, ["titleNews"]);
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn write_read_delete_flow() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // Write an object.
        let (status, body) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "inv", "key": "slot1", "value": {"item": "sword", "count": 3}}]}),
        );
        assert_eq!(status, 200);
        let acks = body.get("acks").and_then(|v| v.as_array()).unwrap();
        assert_eq!(acks.len(), 1);
        assert_eq!(acks[0].get("collection").and_then(|v| v.as_str()), Some("inv"));
        assert_eq!(acks[0].get("user_id").and_then(|v| v.as_str()), Some("steam-user-1"));
        // Read it back.
        let (status, body) = send(
            port,
            "POST",
            "/v2/storage",
            Some(&alice),
            &json!({"object_ids": [{"collection": "inv", "key": "slot1"}]}),
        );
        assert_eq!(status, 200);
        let objects = body.get("objects").and_then(|v| v.as_array()).unwrap();
        assert_eq!(objects.len(), 1);
        let value: Value = serde_json::from_str(objects[0]["value"].as_str().unwrap()).unwrap();
        assert_eq!(value["item"], "sword");
        assert_eq!(objects[0].get("user_id").and_then(|v| v.as_str()), Some("steam-user-1"));
        // Empty object_ids short-circuits.
        let (status, body) = send(port, "POST", "/v2/storage", Some(&alice), &json!({"object_ids": []}));
        assert_eq!(status, 200);
        assert_eq!(body.get("objects").and_then(|v| v.as_array()).unwrap().len(), 0);
        // Delete it.
        let (status, _) = send(
            port,
            "PUT",
            "/v2/storage/delete",
            Some(&alice),
            &json!({"object_ids": [{"collection": "inv", "key": "slot1"}]}),
        );
        assert_eq!(status, 200);
        // Reading it now returns nothing.
        let (status, body) = send(
            port,
            "POST",
            "/v2/storage",
            Some(&alice),
            &json!({"object_ids": [{"collection": "inv", "key": "slot1"}]}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("objects").and_then(|v| v.as_array()).unwrap().len(), 0);
    }

    #[test]
    fn read_permission_filtering() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        // alice writes a private object (permission_read=false) and a public one.
        send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [
                {"collection": "inv", "key": "private", "value": {"x": 1}, "permission_read": false},
                {"collection": "inv", "key": "public", "value": {"x": 2}, "permission_read": true}
            ]}),
        );
        // bob reads alice's private object by owner → not readable (omitted).
        let (status, body) = send(
            port,
            "POST",
            "/v2/storage",
            Some(&bob),
            &json!({"object_ids": [{"collection": "inv", "key": "private", "user_id": "steam-user-1"}]}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("objects").and_then(|v| v.as_array()).unwrap().len(), 0);
        // bob reads alice's public object → readable.
        let (status, body) = send(
            port,
            "POST",
            "/v2/storage",
            Some(&bob),
            &json!({"object_ids": [{"collection": "inv", "key": "public", "user_id": "steam-user-1"}]}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("objects").and_then(|v| v.as_array()).unwrap().len(), 1);
        // alice reads her own private object → readable (owner).
        let (status, body) = send(
            port,
            "POST",
            "/v2/storage",
            Some(&alice),
            &json!({"object_ids": [{"collection": "inv", "key": "private"}]}),
        );
        assert_eq!(status, 200);
        assert_eq!(body.get("objects").and_then(|v| v.as_array()).unwrap().len(), 1);
    }

    #[test]
    fn write_validation_gates() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // Missing collection/key.
        let (status, body) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "", "key": "k", "value": {"x": 1}}]}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid collection or key value supplied. They must be set.")
        );
        // Value not a JSON object.
        let (status, body) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "inv", "key": "k", "value": "[1,2,3]"}]}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Value must be a JSON object.")
        );
        // Empty objects short-circuits to empty acks.
        let (status, body) = send(port, "PUT", "/v2/storage", Some(&alice), &json!({"objects": []}));
        assert_eq!(status, 200);
        assert_eq!(body.get("acks").and_then(|v| v.as_array()).unwrap().len(), 0);
        // A value sent as a JSON-encoded string object is accepted.
        let (status, _) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "inv", "key": "str", "value": "{\"a\":1}"}]}),
        );
        assert_eq!(status, 200);
    }

    #[test]
    fn the_stash_lists_a_bag_before_what_is_in_it() {
        let (_server, port) = booted();
        let token = session_for(port, "device-stash-player", "stash-player");
        let item = |key: &str, container: &str| {
            json!({"collection": "inventory", "key": key,
                   "value": json!({"value": format!("{key}-Item-1-1-0-0-0-{container}")}).to_string()})
        };
        // by key alone the ammo would be listed a page before its bag
        let objects = json!({"objects": [item("1", "9"), item("5", "Stash"), item("9", "Stash")]});
        assert_eq!(send(port, "PUT", "/v2/storage", Some(&token), &objects).0, 200);
        let mut seen = Vec::new();
        let mut cursor = String::new();
        loop {
            let path = format!("/v2/storage/inventory?limit=1&cursor={cursor}");
            let (status, page) = send(port, "GET", &path, Some(&token), &Value::Null);
            assert_eq!(status, 200, "{page}");
            seen.extend(page["objects"].as_array().unwrap().iter().map(|o| o["key"].as_str().unwrap().to_string()));
            cursor = page["cursor"].as_str().unwrap_or("").to_string();
            if cursor.is_empty() {
                break;
            }
        }
        assert_eq!(seen, ["5", "9", "1"]);
    }

    #[test]
    fn list_branches_and_cursor() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // alice writes three public objects in one collection.
        send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [
                {"collection": "inv", "key": "a", "value": {"n": 1}, "permission_read": true},
                {"collection": "inv", "key": "b", "value": {"n": 2}, "permission_read": true},
                {"collection": "inv", "key": "c", "value": {"n": 3}, "permission_read": true}
            ]}),
        );
        // List her own with limit 2 → first two keys + a cursor.
        let (status, body) = send(port, "GET", "/v2/storage/inv?limit=2", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let objects = body.get("objects").and_then(|v| v.as_array()).unwrap();
        assert_eq!(objects.len(), 2);
        let cursor = body.get("cursor").and_then(|v| v.as_str()).unwrap().to_string();
        assert!(!cursor.is_empty());
        // Follow the cursor → the third key.
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/storage/inv?limit=2&cursor={cursor}"),
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        let objects = body.get("objects").and_then(|v| v.as_array()).unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].get("key").and_then(|v| v.as_str()), Some("c"));
        assert_eq!(body.get("cursor").and_then(|v| v.as_str()), Some(""));
        // The cross-user (no user_id) branch lists public objects only.
        let (status, body) = send(port, "GET", "/v2/storage/inv?limit=10", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let objects = body.get("objects").and_then(|v| v.as_array()).unwrap();
        assert_eq!(objects.len(), 3);
        // Limit guard.
        let (status, body) = send(port, "GET", "/v2/storage/inv?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
        // Malformed cursor.
        let (status, body) = send(port, "GET", "/v2/storage/inv?cursor=%21%21%21", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Malformed cursor was used.")
        );
    }

    #[test]
    fn write_occ_version_rejection() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        // Insert an object with an expected version that will not match.
        send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "inv", "key": "occ", "value": {"n": 1}}]}),
        );
        // An OCC if-match against a wrong version → 400 "Storage write rejected.".
        let (status, body) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "inv", "key": "occ", "value": {"n": 2}, "version": "wrong-version"}]}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Storage write rejected.")
        );
        // Insert-only ("*") against an existing row → also rejected.
        let (status, _) = send(
            port,
            "PUT",
            "/v2/storage",
            Some(&alice),
            &json!({"objects": [{"collection": "inv", "key": "occ", "value": {"n": 3}, "version": "*"}]}),
        );
        assert_eq!(status, 400);
    }
}