//! Console HTTP surface + admin dashboard, served on the console port.
//!
//! The API is the nakama-console spine (login, token-guarded admin ops, audit);
//! the dashboard is a single self-contained HTML page (no external assets —
//! lite edition philosophy) that drives it with fetch().

use std::io::BufReader;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use nakama_console::ConsoleError;

use crate::http::{self, Request};
use crate::Server;

/// Bind the console port and serve the dashboard + admin API until process exit.
pub fn spawn(server: Arc<Server>, port: u16) -> std::io::Result<u16> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    let bound = listener.local_addr()?.port();
    server.log.info(&format!(
        "console port (admin dashboard) listening on {}",
        listener.local_addr()?
    ));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let srv = server.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = handle(stream, srv.clone()) {
                            srv.log.debug(&format!("console connection error: {}", e));
                        }
                    });
                }
                Err(_) => break,
            }
        }
    });
    Ok(bound)
}

fn token_of(req: &Request) -> String {
    if let Some(auth) = http::header(&req.headers, "authorization") {
        if let Some(t) = auth.strip_prefix("Bearer ") {
            return t.to_string();
        }
    }
    http::query_param(&req.query, "token").unwrap_or("").to_string()
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn fail(stream: &mut TcpStream, e: &ConsoleError) {
    // auth failures are 401; unknown routes / missing objects are 400/404-ish
    let status = match e {
        ConsoleError::Unauthorized | ConsoleError::BadPassword | ConsoleError::UnknownConsoleUser => 401,
        ConsoleError::NotFound(_) => 400,
    };
    http::respond(stream, status, &format!(r#"{{"error":"{}"}}"#, e));
}

fn handle(stream: TcpStream, server: Arc<Server>) -> std::io::Result<()> {
    let mut stream = stream;
    let mut reader = BufReader::new(stream.try_clone()?);
    let req = match http::read_request(&mut reader)? {
        Some(r) => r,
        None => return Ok(()),
    };
    server.metrics.inc("console_requests");

    // dashboard page
    if req.method == "GET" && (req.path == "/" || req.path == "/console") {
        http::respond_html(&mut stream, 200, DASHBOARD_HTML);
        return Ok(());
    }

    // console login (separate from game accounts)
    if req.method == "POST" && req.path == "/console/login" {
        let body: serde_json::Value =
            serde_json::from_slice(&req.body).unwrap_or(serde_json::json!({}));
        let username = body.get("username").and_then(|v| v.as_str()).unwrap_or("");
        let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
        match server.console.login(username, password) {
            Ok(token) => http::respond(&mut stream, 200, &json(&serde_json::json!({"token": token}))),
            Err(e) => fail(&mut stream, &e),
        }
        return Ok(());
    }

    let token = token_of(&req);
    let body: serde_json::Value =
        serde_json::from_slice(&req.body).unwrap_or(serde_json::json!({}));
    let str_field = |name: &str| body.get(name).and_then(|v| v.as_str()).unwrap_or("").to_string();

    if let Some((status, out)) = accounts_route(&server, &token, &req.method, &req.path, &body) {
        http::respond(&mut stream, status, &out);
        return Ok(());
    }

    let result: Result<String, ConsoleError> = match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/console/users") => server
            .console
            .list_users(&token)
            .map(|users| json(&serde_json::json!({"users": users}))),
        ("POST", "/console/users/update") => server
            .console
            .update_user(
                &token,
                &str_field("user_id"),
                body.get("username").and_then(|v| v.as_str()),
                body.get("email").and_then(|v| v.as_str()),
            )
            .map(|u| json(&serde_json::json!({"user": u}))),
        ("POST", "/console/users/delete") => server
            .console
            .delete_user(&token, &str_field("user_id"))
            .map(|_| r#"{"ok":true}"#.to_string()),
        ("GET", "/console/groups") => server
            .console
            .list_groups(&token)
            .map(|groups| json(&serde_json::json!({"groups": groups}))),
        ("GET", "/console/group-members") => {
            let group = http::query_param(&req.query, "group").unwrap_or("");
            server
                .console
                .group_members(&token, group)
                .map(|members| json(&serde_json::json!({"members": members})))
        }
        ("GET", "/console/storage") => {
            let prefix = http::query_param(&req.query, "prefix").unwrap_or("");
            server
                .console
                .list_storage(&token, prefix)
                .map(|rows| {
                    let rows: Vec<serde_json::Value> = rows
                        .iter()
                        .map(|(owner, obj)| {
                            serde_json::json!({"owner": owner, "object": obj})
                        })
                        .collect();
                    json(&serde_json::json!({"objects": rows}))
                })
        }
        ("POST", "/console/storage/delete") => server
            .console
            .delete_storage(
                &token,
                &str_field("user"),
                &str_field("collection"),
                &str_field("key"),
            )
            .map(|_| r#"{"ok":true}"#.to_string()),
        ("POST", "/console/settings") => server
            .console
            .set_setting(&token, &str_field("key"), &str_field("value"))
            .map(|_| r#"{"ok":true}"#.to_string()),
        _ if req.method == "GET" && req.path.starts_with("/console/settings/") => {
            let key = &req.path["/console/settings/".len()..];
            server
                .console
                .get_setting(&token, key)
                .map(|value| json(&serde_json::json!({"key": key, "value": value})))
        }
        ("GET", "/console/audit") => server
            .console
            .audit_log(&token)
            .map(|log| json(&serde_json::json!({"entries": log}))),
        _ => Err(ConsoleError::NotFound("route")),
    };

    match result {
        Ok(body) => http::respond(&mut stream, 200, &body),
        Err(e) => fail(&mut stream, &e),
    }
    Ok(())
}

/// `/console/accounts*`: the admin's player accounts. None for any other path.
fn accounts_route(server: &Server, token: &str, method: &str, path: &str, body: &serde_json::Value) -> Option<(u16, String)> {
    let rest = path.strip_prefix("/console/accounts")?;
    let field = |name: &str| body.get(name).and_then(|v| v.as_str()).unwrap_or("");
    let id = field("id");
    let action = match (method, rest) {
        ("GET", "") => "list_accounts",
        ("POST", "/reset") => "reset_password",
        ("POST", "/rename") => "rename_account",
        ("POST", "/disable") => "disable_account",
        ("POST", "/delete") => "delete_account",
        _ => return None,
    };
    let refused = |status: u16, e: String| Some((status, serde_json::json!({"error": e}).to_string()));
    if let Err(e) = server.console.authorize(token, action, id) {
        return refused(401, e.to_string());
    }
    let accounts = &server.accounts;
    let ok = || serde_json::json!({"ok": true});
    let result = match action {
        "list_accounts" => Ok(serde_json::json!({"accounts": accounts.list()})),
        "reset_password" => accounts.reset_password(id).map(|p| serde_json::json!({"password": p})),
        "rename_account" => accounts.rename(id, field("username")).map(|_| ok()),
        "disable_account" => {
            let disabled = body.get("disabled").and_then(|v| v.as_bool()).unwrap_or(true);
            accounts.set_disabled(id, disabled).map(|_| ok())
        }
        _ => accounts.delete(id).map(|_| ok()),
    };
    match result {
        Ok(v) => Some((200, v.to_string())),
        Err(e) => refused(400, e.to_string()),
    }
}

/// Single-file admin dashboard. Self-contained: inline CSS + vanilla JS, no
/// external assets, so the lite edition stays dependency-free.
const DASHBOARD_HTML: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Marauders server admin</title>
<style>
body{font:14px/1.5 system-ui,sans-serif;background:#14161a;color:#d7dae0;margin:0}
header{padding:12px 20px;background:#1d2126;border-bottom:1px solid #2c313a;display:flex;gap:16px;align-items:center}
h1{font-size:16px;margin:0}
h2{font-size:14px;margin:0 0 10px}
main{max-width:1000px;margin:20px auto;padding:0 16px}
.card{background:#1d2126;border:1px solid #2c313a;border-radius:8px;padding:16px;margin-bottom:16px}
input,button{font:inherit;background:#14161a;color:#d7dae0;border:1px solid #3a4150;border-radius:6px;padding:6px 10px;margin:2px}
button{cursor:pointer;background:#2b3a55}
button:hover{background:#35486b}
table{border-collapse:collapse;width:100%;margin-top:8px}
td,th{border-bottom:1px solid #2c313a;padding:6px 8px;text-align:left;vertical-align:top}
.muted{color:#8a919c}
.err{color:#e06c75}
code{background:#14161a;padding:1px 5px;border-radius:4px}
pre{background:#14161a;padding:8px;border-radius:6px;overflow-x:auto;margin:6px 0 0}
</style>
</head>
<body>
<header><h1>Marauders server admin</h1><span id="who" class="muted">not logged in</span></header>
<main>
<div class="card" id="login">
  <h2>Console login</h2>
  <input id="u" placeholder="username"><input id="p" type="password" placeholder="password">
  <button onclick="login()">Log in</button><span id="loginerr" class="err"></span>
</div>
<div id="panels" style="display:none">
  <div class="card"><h2>Player accounts</h2><button onclick="loadAccounts()">Refresh</button>
    <table id="accounts"></table></div>
  <div class="card"><h2>Players</h2><button onclick="loadUsers()">Refresh</button>
    <table id="users"></table></div>
  <div class="card"><h2>Crews (groups)</h2><button onclick="loadGroups()">Refresh</button>
    <table id="groups"></table><div id="members"></div></div>
  <div class="card"><h2>Storage</h2><input id="prefix" placeholder="owner prefix (empty = all)">
    <button onclick="loadStorage()">Browse</button><table id="storage"></table></div>
  <div class="card"><h2>Settings</h2>
    <input id="skey" placeholder="key"><input id="sval" placeholder="value"><button onclick="setSetting()">Set</button>
    <input id="gkey" placeholder="get key"><button onclick="getSetting()">Get</button>
    <div id="sout"></div></div>
  <div class="card"><h2>Audit trail</h2><button onclick="loadAudit()">Refresh</button>
    <table id="audit"></table></div>
</div>
</main>
<script>
const $ = id => document.getElementById(id);
let token = null;

async function api(path, opts) {
  opts = opts || {};
  opts.headers = opts.headers || {};
  opts.headers["content-type"] = "application/json";
  if (token) opts.headers["authorization"] = "Bearer " + token;
  const r = await fetch(path, opts);
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
  return j;
}
const post = (path, body) => api(path, {method: "POST", body: JSON.stringify(body)});
const esc = s => String(s).replace(/[&<>"]/g, c => ({"&":"&amp;","<":"&lt;",">":"&gt;","\"":"&quot;"}[c]));

async function login() {
  try {
    const j = await post("/console/login", {username: $("u").value, password: $("p").value});
    token = j.token;
    $("who").textContent = "logged in";
    $("loginerr").textContent = "";
    $("login").style.display = "none";
    $("panels").style.display = "block";
    loadAccounts();
    loadUsers();
  } catch (e) { $("loginerr").textContent = e.message; }
}

async function loadAccounts() {
  try {
    const {accounts} = await api("/console/accounts");
    $("accounts").innerHTML = "<tr><th>number</th><th>name</th><th>state</th><th></th></tr>" +
      accounts.map(a => `<tr><td>${esc(a.number)}</td><td>${esc(a.username)}</td>
        <td>${a.disabled ? "disabled" : a.must_change ? "password reset" : "active"}</td>
        <td><button onclick="accountCall('reset','${esc(a.id)}')">reset password</button>
        <button onclick="accountCall('rename','${esc(a.id)}')">rename</button>
        <button onclick="accountCall('disable','${esc(a.id)}',${!a.disabled})">${a.disabled ? "enable" : "disable"}</button>
        <button onclick="accountCall('delete','${esc(a.id)}')">delete</button></td></tr>`).join("");
  } catch (e) { $("accounts").innerHTML = `<tr><td class="err">${esc(e.message)}</td></tr>`; }
}
async function accountCall(what, id, disabled) {
  const body = {id};
  if (what === "reset" && !confirm("Reset this password? The player is signed out.")) return;
  if (what === "delete" && !confirm("Delete this account for good?")) return;
  if (what === "rename") { body.username = prompt("New name"); if (!body.username) return; }
  if (what === "disable") body.disabled = disabled;
  try {
    const j = await post("/console/accounts/" + what, body);
    if (j.password) prompt("Temporary password. It is shown only now:", j.password);
    loadAccounts();
  } catch (e) { alert(e.message); }
}
async function loadUsers() {
  try {
    const {users} = await api("/console/users");
    $("users").innerHTML = "<tr><th>id</th><th>username</th><th>email</th><th></th></tr>" +
      users.map(u => `<tr><td><code>${esc(u.user_id)}</code></td><td>${esc(u.username)}</td><td>${esc(u.email || "")}</td>
        <td><button onclick="renameUser('${esc(u.user_id)}')">rename</button>
        <button onclick="deleteUser('${esc(u.user_id)}')">delete</button></td></tr>`).join("");
  } catch (e) { $("users").innerHTML = `<tr><td class="err">${esc(e.message)}</td></tr>`; }
}
async function renameUser(id) {
  const name = prompt("new username for " + id);
  if (!name) return;
  try { await post("/console/users/update", {user_id: id, username: name}); loadUsers(); }
  catch (e) { alert(e.message); }
}
async function deleteUser(id) {
  if (!confirm("delete user " + id + "?")) return;
  try { await post("/console/users/delete", {user_id: id}); loadUsers(); }
  catch (e) { alert(e.message); }
}

async function loadGroups() {
  try {
    const {groups} = await api("/console/groups");
    $("groups").innerHTML = "<tr><th>id</th><th>name</th><th>members</th><th></th></tr>" +
      groups.map(g => `<tr><td><code>${esc(g.id)}</code></td><td>${esc(g.name)}</td>
        <td>${(g.members || []).length}</td>
        <td><button onclick="showMembers('${esc(g.id)}')">members</button></td></tr>`).join("");
  } catch (e) { $("groups").innerHTML = `<tr><td class="err">${esc(e.message)}</td></tr>`; }
}
async function showMembers(id) {
  try {
    const {members} = await api("/console/group-members?group=" + encodeURIComponent(id));
    $("members").innerHTML = "<h3>" + esc(id) + "</h3><pre>" + esc(members.join("\n")) + "</pre>";
  } catch (e) { $("members").innerHTML = `<span class="err">${esc(e.message)}</span>`; }
}

async function loadStorage() {
  try {
    const {objects} = await api("/console/storage?prefix=" + encodeURIComponent($("prefix").value));
    $("storage").innerHTML = "<tr><th>owner</th><th>collection</th><th>key</th><th>value</th><th></th></tr>" +
      objects.map(o => `<tr><td><code>${esc(o.owner)}</code></td><td>${esc(o.object.collection)}</td>
        <td>${esc(o.object.key)}</td><td><code>${esc(JSON.stringify(o.object.value).slice(0, 60))}</code></td>
        <td><button onclick="deleteStorage('${esc(o.owner)}','${esc(o.object.collection)}','${esc(o.object.key)}')">delete</button></td></tr>`).join("");
  } catch (e) { $("storage").innerHTML = `<tr><td class="err">${esc(e.message)}</td></tr>`; }
}
async function deleteStorage(owner, collection, key) {
  if (!confirm("delete " + owner + "." + collection + "." + key + "?")) return;
  try { await post("/console/storage/delete", {user: owner, collection, key}); loadStorage(); }
  catch (e) { alert(e.message); }
}

async function setSetting() {
  try { await post("/console/settings", {key: $("skey").value, value: $("sval").value}); $("sout").textContent = "saved."; }
  catch (e) { $("sout").textContent = e.message; }
}
async function getSetting() {
  try {
    const j = await api("/console/settings/" + encodeURIComponent($("gkey").value));
    $("sout").textContent = j.key + " = " + j.value;
  } catch (e) { $("sout").textContent = e.message; }
}

async function loadAudit() {
  try {
    const {entries} = await api("/console/audit");
    $("audit").innerHTML = "<tr><th>admin</th><th>action</th><th>target</th><th>at</th></tr>" +
      entries.slice().reverse().map(e => `<tr><td>${esc(e.admin)}</td><td>${esc(e.action)}</td>
        <td><code>${esc(e.target)}</code></td><td class="muted">${new Date(e.at * 1000).toLocaleString()}</td></tr>`).join("");
  } catch (e) { $("audit").innerHTML = `<tr><td class="err">${esc(e.message)}</td></tr>`; }
}
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    #[test]
    fn the_admin_manages_player_accounts() {
        let mut cfg = Config::test();
        cfg.console_password = "pw".to_string();
        let server = Server::boot(cfg);
        let admin = server.console.login("admin", "pw").unwrap();
        let (p, old) = server.accounts.register("Bob", "password1").unwrap();
        let call = |token: &str, method: &str, path: &str, body: serde_json::Value| {
            let (status, out) = accounts_route(&server, token, method, path, &body).unwrap();
            (status, serde_json::from_str::<serde_json::Value>(&out).unwrap())
        };
        let id = serde_json::json!({"id": p.id});
        assert_eq!(call("nope", "GET", "/console/accounts", id.clone()).0, 401);
        assert_eq!(call("nope", "POST", "/console/accounts/reset", id.clone()).0, 401);
        assert!(server.accounts.player_for(&old).is_ok(), "a refused call changes nothing");

        let (status, list) = call(&admin, "GET", "/console/accounts", id.clone());
        assert_eq!((status, list["accounts"][0]["username"].as_str()), (200, Some("Bob")));
        assert!(!list.to_string().contains("password"));
        let (status, v) = call(&admin, "POST", "/console/accounts/reset", id.clone());
        assert_eq!(status, 200);
        server.accounts.login("Bob", v["password"].as_str().unwrap()).unwrap();
        assert_eq!(call(&admin, "POST", "/console/accounts/rename", serde_json::json!({"id": p.id, "username": "Rob"})).0, 200);
        assert_eq!(call(&admin, "POST", "/console/accounts/disable", serde_json::json!({"id": p.id, "disabled": true})).0, 200);
        assert!(server.accounts.list()[0].disabled);
        assert_eq!(call(&admin, "POST", "/console/accounts/delete", id.clone()).0, 200);
        assert!(server.accounts.list().is_empty());
        assert_eq!(call(&admin, "POST", "/console/accounts/delete", id).0, 400);
        let audit: Vec<String> = server.console.audit_log(&admin).unwrap().into_iter().map(|e| e.action).collect();
        for action in ["list_accounts", "reset_password", "rename_account", "disable_account", "delete_account"] {
            assert!(audit.iter().any(|a| a == action), "{action} not in the audit trail");
        }
    }

    use super::*;
    use crate::config::Config;
    use crate::Server;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn boot() -> Arc<Server> {
        let mut cfg = Config::test();
        cfg.console_password = "pw".to_string();
        Arc::new(Server::boot(cfg))
    }

    fn request(port: u16, raw: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
        stream.flush().unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    fn status_of(resp: &str) -> u16 {
        resp.split(' ').nth(1).unwrap_or("0").parse().unwrap_or(0)
    }

    fn body_of(resp: &str) -> &str {
        resp.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("")
    }

    #[test]
    fn dashboard_serves_and_console_login_guards_admin() {
        let server = boot();
        let port = spawn(server.clone(), 0).unwrap();

        // dashboard page
        let resp = request(port, "GET / HTTP/1.1\r\nHost: x\r\n\r\n");
        assert_eq!(status_of(&resp), 200);
        assert!(resp.contains("Marauders server admin"));
        assert!(resp.contains("text/html"));

        // login rejects bad password, accepts good one
        let bad_body = r#"{"username":"admin","password":"nope"}"#;
        let bad = request(
            port,
            &format!(
                "POST /console/login HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                bad_body.len(),
                bad_body
            ),
        );
        assert_eq!(status_of(&bad), 401);
        let good_body = r#"{"username":"admin","password":"pw"}"#;
        let good = request(
            port,
            &format!(
                "POST /console/login HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                good_body.len(),
                good_body
            ),
        );
        assert_eq!(status_of(&good), 200);
        let token: String = serde_json::from_str::<serde_json::Value>(body_of(&good))
            .unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();

        // admin op: unauthorized without token, 200 with
        let anon = request(port, "GET /console/users HTTP/1.1\r\nHost: x\r\n\r\n");
        assert_eq!(status_of(&anon), 401);
        let ok = request(
            port,
            &format!(
                "GET /console/users HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\n\r\n",
                token
            ),
        );
        assert_eq!(status_of(&ok), 200);
        assert!(body_of(&ok).contains("\"users\":[]"));

        // audit records the guarded call
        let audit = request(
            port,
            &format!(
                "GET /console/audit HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\n\r\n",
                token
            ),
        );
        assert!(body_of(&audit).contains("list_users"));
    }
}