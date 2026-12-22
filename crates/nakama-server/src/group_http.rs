//! The native group surface — the port of the oracle's `api_group.go`
//! handlers, at the grpc-gateway paths apigrpc.proto declares:
//!
//! - `POST /v2/group` — `CreateGroup` (name/lang_tag/description/avatar_url/
//!   open/max_count body; name required, max_count defaults to 100),
//! - `GET /v2/group` — `ListGroups` (name/lang_tag/open/members/limit/cursor
//!   query; the oracle's nine filter branches live in the store),
//! - `PUT /v2/group/{group_id}` — `UpdateGroup` (nullable name/description/
//!   lang_tag/avatar_url/open body),
//! - `DELETE /v2/group/{group_id}` — `DeleteGroup`,
//! - `POST /v2/group/{group_id}/join` — `JoinGroup`,
//! - `POST /v2/group/{group_id}/leave` — `LeaveGroup`,
//! - `POST /v2/group/{group_id}/add` — `AddGroupUsers` (`user_ids` body),
//! - `POST /v2/group/{group_id}/kick` — `KickGroupUsers`,
//! - `POST /v2/group/{group_id}/ban` — `BanGroupUsers`,
//! - `POST /v2/group/{group_id}/promote` — `PromoteGroupUsers`,
//! - `POST /v2/group/{group_id}/demote` — `DemoteGroupUsers`,
//! - `GET /v2/group/{group_id}/user` — `ListGroupUsers` (limit/state/cursor),
//! - `GET /v2/user/{user_id}/group` — `ListUserGroups` (limit/state/cursor).
//!
//! Like the oracle's API methods these are session-gated: no token, or an
//! unknown one, is a 401. Error statuses mirror the gateway's default gRPC
//! mapping (grpc-gateway v2 `HTTPStatusFromCode`: InvalidArgument → 400,
//! NotFound → 404, AlreadyExists → 409, Internal → 500) with the oracle's own
//! texts — note the deliberate asymmetries: `UpdateGroup`'s permission error
//! is a 404 ("Group not found or you're not allowed to update.") while
//! `DeleteGroup`'s is a 400, and `DemoteGroupUsers` rejects an empty
//! `user_ids` ("User IDs must be set.") where add/kick/ban/promote treat it as
//! success.
//!
//! Documented divergences from the oracle (see the `nakama-core` `group`
//! module header for the store-level ones):
//! - group/user ids are the house's seq strings, not uuids, so the oracle's
//!   `uuid.FromString` format checks ("Group ID must be a valid ID.", "User ID
//!   must be a valid ID.") are skipped — a malformed id reaches the store,
//!   which reports it like a valid-but-nonexistent id;
//! - the oracle's empty-id guards ("Group ID must be set.", "User ID must be
//!   set.") are subsumed by path routing: an empty id segment never matches a
//!   group route, so it 404s before the handler runs;
//! - wire keys follow the house's snake_case convention (the proto emits
//!   camelCase); a group user's `user` object is the lean auth-account join
//!   (id/username/display_name), and edges whose destination account is gone
//!   are dropped, as the oracle's inner join does;
//! - `ListGroups`' `open` query param is accepted as the exact strings
//!   "true"/"false"; any other value is treated as unset (the gateway would
//!   reject a malformed bool before it reaches the core).

use std::net::TcpStream;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use nakama_core::{GroupError, PendingGroupNotification};
use nakama_protocol::Session;

use crate::http::{self, Request};
use crate::Server;

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn query_num(query: &str, key: &str) -> Option<i64> {
    http::query_param(query, key).and_then(|v| v.parse().ok())
}

/// The lean user object the oracle's GroupUser message carries: the house
/// joins the auth account instead of emitting the full User record. `None`
/// when the account is gone — the caller drops the row, as the oracle's inner
/// join does.
fn user_object(server: &Server, user_id: &str) -> Option<Value> {
    let acc = server.auth.get_user(user_id).ok()?;
    Some(json!({
        "id": acc.user_id,
        "username": acc.username,
        "display_name": acc.display_name.unwrap_or_default(),
    }))
}

/// The `user_ids` body array shared by the add/kick/ban/promote/demote routes.
fn body_user_ids(body: &Value) -> Vec<String> {
    body.get("user_ids")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// The username lookup the store's membership ops use in place of the
/// oracle's `SELECT username FROM users`.
fn username_of(server: &Server) -> impl Fn(&str) -> Option<String> + '_ {
    move |uid: &str| server.auth.get_user(uid).ok().map(|a| a.username)
}

/// Persist the oracle's group notifications through the notification store
/// (the persistence half of the oracle's `NotificationSend` fan-out). Unlike
/// the friend notices, a group notification carries its own content document.
fn deliver_group_notifications(
    server: &Server,
    session: &Session,
    pending: &[PendingGroupNotification],
    now: i64,
) {
    for p in pending {
        server.notifications.send(
            std::slice::from_ref(&p.to),
            &p.subject,
            &p.content,
            p.code,
            &session.user_id,
            now,
        );
    }
}

/// Handle a request whose path is a group route; returns true when the path
/// was consumed here (the caller stops routing).
pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let is_group = req.path.starts_with("/v2/group");
    let is_user_group = req.path.starts_with("/v2/user/") && req.path.ends_with("/group");
    if !is_group && !is_user_group {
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
    if is_group {
        let rest = req.path.strip_prefix("/v2/group").unwrap_or("");
        let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        match (req.method.as_str(), segs.as_slice()) {
            ("POST", []) => create(stream, server, req, &session),
            ("GET", []) => list_groups(stream, server, req),
            ("PUT", [id]) => update(stream, server, req, &session, id),
            ("DELETE", [id]) => delete(stream, server, id, &session),
            ("POST", [id, "join"]) => join(stream, server, id, &session),
            ("POST", [id, "leave"]) => leave(stream, server, id, &session),
            ("POST", [id, "add"]) => add_users(stream, server, req, &session, id),
            ("POST", [id, "kick"]) => kick_users(stream, server, req, &session, id),
            ("POST", [id, "ban"]) => ban_users(stream, server, req, &session, id),
            ("POST", [id, "promote"]) => promote_users(stream, server, req, &session, id),
            ("POST", [id, "demote"]) => demote_users(stream, server, req, &session, id),
            ("GET", [id, "user"]) => list_group_users(stream, server, req, id),
            _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
        }
        return true;
    }
    // GET /v2/user/{user_id}/group — ListUserGroups.
    let rest = req.path.strip_prefix("/v2/user").unwrap_or("");
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", [user_id, "group"]) => list_user_groups(stream, server, req, user_id),
        _ => http::respond(stream, 404, r#"{"error":"not found"}"#),
    }
    true
}

/// `CreateGroup`: the name-required + max-count guards, then the store create.
fn create(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
    if name.is_empty() {
        http::respond(stream, 400, r#"{"error":"Group name must be set."}"#);
        return;
    }
    // The oracle's max-count rule: 0/unset defaults to 100, a negative is a
    // 400, otherwise the given value.
    let max_count = match body.get("max_count").and_then(|v| v.as_i64()) {
        None | Some(0) => 100,
        Some(v) if v < 1 => {
            http::respond(stream, 400, r#"{"error":"Group max count must be >= 1 when set."}"#);
            return;
        }
        Some(v) => v as i32,
    };
    let lang = body.get("lang_tag").and_then(|v| v.as_str()).unwrap_or("");
    let description = body.get("description").and_then(|v| v.as_str()).unwrap_or("");
    let avatar_url = body.get("avatar_url").and_then(|v| v.as_str()).unwrap_or("");
    let open = body.get("open").and_then(|v| v.as_bool()).unwrap_or(false);
    let now = now_secs();
    match server.groups.create(
        &session.user_id,
        &session.user_id,
        name,
        lang,
        description,
        avatar_url,
        "",
        open,
        max_count,
        now,
    ) {
        Ok(group) => http::respond(
            stream,
            200,
            &serde_json::to_string(&group).unwrap_or_else(|_| "{}".to_string()),
        ),
        Err(GroupError::GroupNameInUse) => {
            http::respond(stream, 409, r#"{"error":"Group name is in use."}"#)
        }
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to create group."}"#),
    }
}

/// `ListGroups`: the oracle's limit guard (default 1, 1..100), the
/// name/lang/open/members filters, then the store's nine-branch listing.
fn list_groups(stream: &mut TcpStream, server: &Server, req: &Request) {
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
    let name = http::query_param(&req.query, "name").unwrap_or("");
    let lang_tag = http::query_param(&req.query, "lang_tag").unwrap_or("");
    let open = match http::query_param(&req.query, "open") {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    };
    let edge_count = query_num(&req.query, "members").map(|v| v as i32).unwrap_or(-1);
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    match server.groups.list_groups(name, lang_tag, open, edge_count, limit, cursor) {
        Ok(page) => {
            let groups: Vec<Value> = page
                .groups
                .iter()
                .map(|g| serde_json::to_value(g).unwrap_or(Value::Null))
                .collect();
            http::respond(
                stream,
                200,
                &json!({"groups": groups, "cursor": page.cursor}).to_string(),
            );
        }
        Err(GroupError::InvalidFilterCombination) => http::respond(
            stream,
            400,
            r#"{"error":"name filter cannot be combined with any other filter"}"#,
        ),
        // The oracle's ListGroups cursor decode error is its own text.
        Err(GroupError::InvalidCursor) => {
            http::respond(stream, 400, r#"{"error":"Malformed cursor was used."}"#)
        }
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to list groups."}"#),
    }
}

/// `UpdateGroup`: the per-field empty guards (name/lang present-but-empty),
/// then the store update with the nullable field set.
fn update(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session, id: &str) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let name = body.get("name").and_then(|v| v.as_str());
    if let Some(n) = name {
        if n.is_empty() {
            http::respond(stream, 400, r#"{"error":"Group name cannot be empty."}"#);
            return;
        }
    }
    let lang = body.get("lang_tag").and_then(|v| v.as_str());
    if let Some(l) = lang {
        if l.is_empty() {
            http::respond(stream, 400, r#"{"error":"Group language cannot be empty."}"#);
            return;
        }
    }
    let description = body.get("description").and_then(|v| v.as_str());
    let avatar_url = body.get("avatar_url").and_then(|v| v.as_str());
    let open = body.get("open").and_then(|v| v.as_bool());
    let now = now_secs();
    match server.groups.update(id, &session.user_id, name, lang, description, avatar_url, None, open, None, now)
    {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            404,
            r#"{"error":"Group not found or you're not allowed to update."}"#,
        ),
        Err(GroupError::NoUpdateOps) => {
            http::respond(stream, 400, r#"{"error":"Specify at least one field to update."}"#)
        }
        Err(GroupError::NotUpdated) => {
            http::respond(stream, 400, r#"{"error":"No new fields in group update."}"#)
        }
        Err(GroupError::GroupNameInUse) => {
            http::respond(stream, 400, r#"{"error":"Group name is in use."}"#)
        }
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to update group."}"#),
    }
}

/// `DeleteGroup`.
fn delete(stream: &mut TcpStream, server: &Server, id: &str, session: &Session) {
    match server.groups.delete(id, &session.user_id) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            400,
            r#"{"error":"Group not found or you're not allowed to delete."}"#,
        ),
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to delete group."}"#),
    }
}

/// `JoinGroup`: an open-group join or a closed-group request; the store
/// returns the pending admin notifications for the closed case.
fn join(stream: &mut TcpStream, server: &Server, id: &str, session: &Session) {
    let now = now_secs();
    match server.groups.join(id, &session.user_id, &session.username, now) {
        Ok(pending) => {
            deliver_group_notifications(server, session, &pending, now);
            http::respond(stream, 200, "{}");
        }
        Err(GroupError::NotFound) => http::respond(stream, 404, r#"{"error":"Group not found."}"#),
        Err(GroupError::Full) => http::respond(stream, 400, r#"{"error":"Group is full."}"#),
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to join group."}"#),
    }
}

/// `LeaveGroup`.
fn leave(stream: &mut TcpStream, server: &Server, id: &str, session: &Session) {
    let now = now_secs();
    match server.groups.leave(id, &session.user_id, now) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(GroupError::LastSuperadmin) => http::respond(
            stream,
            400,
            r#"{"error":"Cannot leave group when you are the last superadmin."}"#,
        ),
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to leave group."}"#),
    }
}

/// `AddGroupUsers`: empty user_ids short-circuits to success (the oracle),
/// then the store add with the GroupAdd notification fan-out.
fn add_users(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session, id: &str) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let user_ids = body_user_ids(&body);
    if user_ids.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let now = now_secs();
    let uname = username_of(server);
    match server.groups.add_users(id, &session.user_id, &user_ids, now, &uname) {
        Ok(pending) => {
            deliver_group_notifications(server, session, &pending, now);
            http::respond(stream, 200, "{}");
        }
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            404,
            r#"{"error":"Group not found or permission denied."}"#,
        ),
        Err(GroupError::Full) => http::respond(stream, 400, r#"{"error":"Group is full."}"#),
        Err(GroupError::UserNotFound) => {
            http::respond(stream, 400, r#"{"error":"One or more users not found."}"#)
        }
        Err(_) => {
            http::respond(stream, 500, r#"{"error":"Error while trying to add users to a group."}"#)
        }
    }
}

/// `KickGroupUsers`.
fn kick_users(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session, id: &str) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let user_ids = body_user_ids(&body);
    if user_ids.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let now = now_secs();
    let uname = username_of(server);
    match server.groups.remove_users(id, &session.user_id, &user_ids, false, now, &uname) {
        Ok(_) => http::respond(stream, 200, "{}"),
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            404,
            r#"{"error":"Group not found or permission denied."}"#,
        ),
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to kick users from a group."}"#),
    }
}

/// `BanGroupUsers`.
fn ban_users(stream: &mut TcpStream, server: &Server, req: &Request, session: &Session, id: &str) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let user_ids = body_user_ids(&body);
    if user_ids.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let now = now_secs();
    let uname = username_of(server);
    match server.groups.remove_users(id, &session.user_id, &user_ids, true, now, &uname) {
        Ok(_) => http::respond(stream, 200, "{}"),
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            404,
            r#"{"error":"Group not found or permission denied."}"#,
        ),
        Err(_) => http::respond(stream, 500, r#"{"error":"Error while trying to ban users from a group."}"#),
    }
}

/// `PromoteGroupUsers`.
fn promote_users(
    stream: &mut TcpStream,
    server: &Server,
    req: &Request,
    session: &Session,
    id: &str,
) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let user_ids = body_user_ids(&body);
    if user_ids.is_empty() {
        http::respond(stream, 200, "{}");
        return;
    }
    let now = now_secs();
    let uname = username_of(server);
    match server.groups.shift_users(id, &session.user_id, &user_ids, true, now, &uname) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            404,
            r#"{"error":"Group not found or permission denied."}"#,
        ),
        Err(GroupError::Full) => http::respond(stream, 400, r#"{"error":"Group is full."}"#),
        Err(_) => {
            http::respond(stream, 500, r#"{"error":"Error while trying to promote users in a group."}"#)
        }
    }
}

/// `DemoteGroupUsers` — note the oracle rejects an empty `user_ids` here
/// (unlike add/kick/ban/promote, which succeed on empty).
fn demote_users(
    stream: &mut TcpStream,
    server: &Server,
    req: &Request,
    session: &Session,
    id: &str,
) {
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let user_ids = body_user_ids(&body);
    if user_ids.is_empty() {
        http::respond(stream, 400, r#"{"error":"User IDs must be set."}"#);
        return;
    }
    let now = now_secs();
    let uname = username_of(server);
    match server.groups.shift_users(id, &session.user_id, &user_ids, false, now, &uname) {
        Ok(()) => http::respond(stream, 200, "{}"),
        Err(GroupError::PermissionDenied) => http::respond(
            stream,
            404,
            r#"{"error":"Group not found or permission denied."}"#,
        ),
        Err(GroupError::Full) => http::respond(stream, 400, r#"{"error":"Group is full."}"#),
        Err(_) => {
            http::respond(stream, 500, r#"{"error":"Error while trying to demote users in a group."}"#)
        }
    }
}

/// `ListGroupUsers`: the oracle's limit (default 100, 1..100) + state (0..4)
/// guards, then the store page with the user-object join.
fn list_group_users(stream: &mut TcpStream, server: &Server, req: &Request, id: &str) {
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
    let state = match http::query_param(&req.query, "state") {
        None => None,
        Some(v) => match v.parse::<i32>() {
            Ok(s) if (0..=4).contains(&s) => Some(s),
            _ => {
                http::respond(
                    stream,
                    400,
                    r#"{"error":"Invalid state - state must be between 0 and 4."}"#,
                );
                return;
            }
        },
    };
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    let exists = |uid: &str| server.auth.get_user(uid).is_ok();
    match server.groups.list_group_users(id, limit, state, cursor, &exists) {
        Ok(page) => {
            let mut users = Vec::new();
            for u in &page.users {
                let Some(user) = user_object(server, &u.user_id) else { continue };
                users.push(json!({"user": user, "state": u.state}));
            }
            http::respond(
                stream,
                200,
                &json!({"group_users": users, "cursor": page.cursor}).to_string(),
            );
        }
        Err(GroupError::InvalidCursor) => {
            http::respond(stream, 400, r#"{"error":"Cursor is invalid."}"#)
        }
        Err(_) => {
            http::respond(stream, 500, r#"{"error":"Error while trying to list users in a group."}"#)
        }
    }
}

/// `ListUserGroups`: the same limit/state guards, then the store page with the
/// group-object join.
fn list_user_groups(stream: &mut TcpStream, server: &Server, req: &Request, user_id: &str) {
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
    let state = match http::query_param(&req.query, "state") {
        None => None,
        Some(v) => match v.parse::<i32>() {
            Ok(s) if (0..=4).contains(&s) => Some(s),
            _ => {
                http::respond(
                    stream,
                    400,
                    r#"{"error":"Invalid state - state must be between 0 and 4."}"#,
                );
                return;
            }
        },
    };
    let cursor = http::query_param(&req.query, "cursor").unwrap_or("");
    match server.groups.list_user_groups(user_id, limit, state, cursor) {
        Ok(page) => {
            let mut groups = Vec::new();
            for ug in &page.groups {
                let g = serde_json::to_value(&ug.group).unwrap_or(Value::Null);
                groups.push(json!({"group": g, "state": ug.state}));
            }
            http::respond(
                stream,
                200,
                &json!({"user_groups": groups, "cursor": page.cursor}).to_string(),
            );
        }
        Err(GroupError::InvalidCursor) => {
            http::respond(stream, 400, r#"{"error":"Cursor is invalid."}"#)
        }
        Err(_) => {
            http::respond(stream, 500, r#"{"error":"Error while trying to list groups for a user."}"#)
        }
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
    fn group_surface_requires_session() {
        let (_s, port) = booted();
        for (method, path) in [
            ("POST", "/v2/group"),
            ("GET", "/v2/group"),
            ("PUT", "/v2/group/g1"),
            ("DELETE", "/v2/group/g1"),
            ("POST", "/v2/group/g1/join"),
            ("POST", "/v2/group/g1/leave"),
            ("POST", "/v2/group/g1/add"),
            ("POST", "/v2/group/g1/kick"),
            ("POST", "/v2/group/g1/ban"),
            ("POST", "/v2/group/g1/promote"),
            ("POST", "/v2/group/g1/demote"),
            ("GET", "/v2/group/g1/user"),
            ("GET", "/v2/user/steam-user-1/group"),
        ] {
            let (status, _) = send(port, method, path, None, &json!({}));
            assert_eq!(status, 401, "{method} {path}");
        }
    }

    #[test]
    fn create_join_list_flow() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        // alice creates an open group.
        let (status, body) = send(
            port,
            "POST",
            "/v2/group",
            Some(&alice),
            &json!({"name": "Alpha", "open": true, "max_count": 10}),
        );
        assert_eq!(status, 200);
        let gid = body.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        assert_eq!(body.get("edge_count").and_then(|v| v.as_i64()), Some(1));
        // bob joins the open group → becomes a member.
        let (status, _) = send(port, "POST", &format!("/v2/group/{gid}/join"), Some(&bob), &json!({}));
        assert_eq!(status, 200);
        // alice lists the group's users: herself (superadmin) + bob (member).
        let (status, body) = send(port, "GET", &format!("/v2/group/{gid}/user"), Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let users = body.get("group_users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 2);
        assert_eq!(users[0].get("state").and_then(|v| v.as_i64()), Some(0)); // alice superadmin
        assert_eq!(users[1].get("state").and_then(|v| v.as_i64()), Some(2)); // bob member
        assert_eq!(
            users[1].get("user").and_then(|u| u.get("username")).and_then(|v| v.as_str()),
            Some("bob")
        );
        // bob lists his groups: the one group, as a member.
        let (status, body) = send(port, "GET", "/v2/user/steam-user-2/group", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        let groups = body.get("user_groups").and_then(|v| v.as_array()).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].get("state").and_then(|v| v.as_i64()), Some(2));
        assert_eq!(
            groups[0].get("group").and_then(|g| g.get("id")).and_then(|v| v.as_str()),
            Some(gid.as_str())
        );
        // ListGroups finds it by name prefix.
        let (status, body) = send(port, "GET", "/v2/group?name=Alpha", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let groups = body.get("groups").and_then(|v| v.as_array()).unwrap();
        assert_eq!(groups.len(), 1);
    }

    #[test]
    fn closed_group_join_notifies_admins() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        let (status, body) = send(
            port,
            "POST",
            "/v2/group",
            Some(&alice),
            &json!({"name": "Secret", "open": false}),
        );
        assert_eq!(status, 200);
        let gid = body.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        // bob requests to join the closed group.
        let (status, _) = send(port, "POST", &format!("/v2/group/{gid}/join"), Some(&bob), &json!({}));
        assert_eq!(status, 200);
        // alice (the admin) gets the join-request notification (code -5).
        let (status, body) = send(port, "GET", "/v2/notification?limit=10", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let notes = body.get("notifications").and_then(|v| v.as_array()).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].get("code").and_then(|v| v.as_i64()), Some(-5));
        assert_eq!(
            notes[0].get("subject").and_then(|v| v.as_str()),
            Some("User bob wants to join your group")
        );
        // The request is visible at state 3, and is hidden from the default
        // (0..3 excludes only state 4, so state 3 shows by default).
        let (status, body) = send(port, "GET", &format!("/v2/group/{gid}/user?state=3"), Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let users = body.get("group_users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].get("state").and_then(|v| v.as_i64()), Some(3));
    }

    #[test]
    fn add_kick_ban_flow() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        session_for(port, "user-3", "carol");
        let (status, body) = send(
            port,
            "POST",
            "/v2/group",
            Some(&alice),
            &json!({"name": "Crew", "open": true, "max_count": 10}),
        );
        assert_eq!(status, 200);
        let gid = body.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        // alice adds bob + carol (both become members; each gets a GroupAdd note).
        let (status, _) = send(
            port,
            "POST",
            &format!("/v2/group/{gid}/add"),
            Some(&alice),
            &json!({"user_ids": ["steam-user-2", "steam-user-3"]}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", "/v2/notification?limit=10", Some(&bob), &json!({}));
        assert_eq!(status, 200);
        let notes = body.get("notifications").and_then(|v| v.as_array()).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].get("code").and_then(|v| v.as_i64()), Some(-4));
        // alice kicks carol: she is removed entirely.
        let (status, _) = send(
            port,
            "POST",
            &format!("/v2/group/{gid}/kick"),
            Some(&alice),
            &json!({"user_ids": ["steam-user-3"]}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", &format!("/v2/group/{gid}/user"), Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let users = body.get("group_users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 2); // alice + bob; carol gone
        // alice bans bob: he moves to state 4 (hidden from the default window).
        let (status, _) = send(
            port,
            "POST",
            &format!("/v2/group/{gid}/ban"),
            Some(&alice),
            &json!({"user_ids": ["steam-user-2"]}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", &format!("/v2/group/{gid}/user"), Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let users = body.get("group_users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 1); // only alice (bob banned, hidden by default)
        let (status, body) = send(
            port,
            "GET",
            &format!("/v2/group/{gid}/user?state=4"),
            Some(&alice),
            &json!({}),
        );
        assert_eq!(status, 200);
        let users = body.get("group_users").and_then(|v| v.as_array()).unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].get("state").and_then(|v| v.as_i64()), Some(4));
    }

    #[test]
    fn validation_and_permission_gates() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let bob = session_for(port, "user-2", "bob");
        // Name required.
        let (status, body) = send(port, "POST", "/v2/group", Some(&alice), &json!({"name": ""}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Group name must be set."));
        // Duplicate name → 409.
        send(port, "POST", "/v2/group", Some(&alice), &json!({"name": "Alpha"}));
        let (status, body) = send(port, "POST", "/v2/group", Some(&bob), &json!({"name": "Alpha"}));
        assert_eq!(status, 409);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Group name is in use."));
        // max_count < 1 → 400.
        let (status, _) = send(port, "POST", "/v2/group", Some(&alice), &json!({"name": "Beta", "max_count": 0}));
        assert_eq!(status, 200); // 0 means unset → default 100
        let (status, body) = send(port, "POST", "/v2/group", Some(&alice), &json!({"name": "Gamma", "max_count": -5}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Group max count must be >= 1 when set.")
        );
        // ListGroups limit guard.
        let (status, body) = send(port, "GET", "/v2/group?limit=0", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid limit - limit must be between 1 and 100.")
        );
        // Name filter cannot combine.
        let (status, body) = send(port, "GET", "/v2/group?name=Al&lang_tag=en", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("name filter cannot be combined with any other filter")
        );
        // ListGroupUsers state guard.
        let (status, body) = send(port, "GET", "/v2/group/g1/user?state=5", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Invalid state - state must be between 0 and 4.")
        );
        // Malformed cursor on the edge listings.
        let (status, body) = send(port, "GET", "/v2/group/g1/user?cursor=%21%21%21", Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Cursor is invalid."));
        // Demote rejects empty user_ids (the divergence).
        let (status, body) = send(port, "POST", "/v2/group/g1/demote", Some(&alice), &json!({"user_ids": []}));
        assert_eq!(status, 400);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("User IDs must be set."));
        // Joining a missing group → 404.
        let (status, body) = send(port, "POST", "/v2/group/nope/join", Some(&alice), &json!({}));
        assert_eq!(status, 404);
        assert_eq!(body.get("error").and_then(|v| v.as_str()), Some("Group not found."));
        // A member cannot add users or update the group.
        let (status, body) = send(port, "POST", "/v2/group", Some(&alice), &json!({"name": "Crew", "open": true}));
        assert_eq!(status, 200);
        let gid = body.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        send(port, "POST", &format!("/v2/group/{gid}/join"), Some(&bob), &json!({}));
        let (status, body) = send(
            port,
            "POST",
            &format!("/v2/group/{gid}/add"),
            Some(&bob),
            &json!({"user_ids": ["steam-user-3"]}),
        );
        assert_eq!(status, 404); // bob is a member, not admin
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Group not found or permission denied.")
        );
        let (status, body) = send(
            port,
            "PUT",
            &format!("/v2/group/{gid}"),
            Some(&bob),
            &json!({"name": "Hijack"}),
        );
        assert_eq!(status, 404);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Group not found or you're not allowed to update.")
        );
        // The last superadmin cannot leave.
        let (status, body) = send(port, "POST", &format!("/v2/group/{gid}/leave"), Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Cannot leave group when you are the last superadmin.")
        );
    }

    #[test]
    fn update_group_flow() {
        let (_s, port) = booted();
        let alice = session_for(port, "user-1", "alice");
        let (status, body) = send(port, "POST", "/v2/group", Some(&alice), &json!({"name": "Alpha"}));
        assert_eq!(status, 200);
        let gid = body.get("id").and_then(|v| v.as_str()).unwrap().to_string();
        // No fields → NoUpdateOps.
        let (status, body) = send(port, "PUT", &format!("/v2/group/{gid}"), Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Specify at least one field to update.")
        );
        // Rename + close.
        let (status, _) = send(
            port,
            "PUT",
            &format!("/v2/group/{gid}"),
            Some(&alice),
            &json!({"name": "Renamed", "open": false}),
        );
        assert_eq!(status, 200);
        let (status, body) = send(port, "GET", "/v2/group?name=Renamed", Some(&alice), &json!({}));
        assert_eq!(status, 200);
        assert_eq!(body.get("groups").and_then(|v| v.as_array()).unwrap().len(), 1);
        // Empty name → 400.
        let (status, body) = send(
            port,
            "PUT",
            &format!("/v2/group/{gid}"),
            Some(&alice),
            &json!({"name": ""}),
        );
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Group name cannot be empty.")
        );
        // Delete as the superadmin → 200; re-delete → the caller no longer has
        // an edge, so the permission gate fires (400).
        let (status, _) = send(port, "DELETE", &format!("/v2/group/{gid}"), Some(&alice), &json!({}));
        assert_eq!(status, 200);
        let (status, body) = send(port, "DELETE", &format!("/v2/group/{gid}"), Some(&alice), &json!({}));
        assert_eq!(status, 400);
        assert_eq!(
            body.get("error").and_then(|v| v.as_str()),
            Some("Group not found or you're not allowed to delete.")
        );
    }
}