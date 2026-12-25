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

    // the dashboard's background pictures: nothing but pictures, chosen by number
    if req.method == "GET" && (req.path == "/console/art" || req.path.starts_with("/console/art/")) {
        let dir = std::env::var_os("MARAUDERS_ART_DIR").map_or_else(|| "config/artwork".into(), std::path::PathBuf::from);
        match req.path.strip_prefix("/console/art/") {
            None => http::respond(&mut stream, 200, &json(&serde_json::json!({"count": art::count(&dir)}))),
            Some(n) => match n.parse().ok().and_then(|n| art::picture(&dir, n)) {
                Some((kind, bytes)) => http::respond_bytes(&mut stream, kind, &bytes)?,
                None => http::respond(&mut stream, 404, r#"{"error":"no such picture"}"#),
            },
        }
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
        // polled by the open page, so it is not written to the audit trail
        ("GET", "/console/status") => server.console.check(&token).map(|_| status_json(&server)),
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

/// Single-file admin dashboard. Self-contained: inline CSS, vanilla JS and our logo, no external assets, so
/// the lite edition stays dependency-free.
const DASHBOARD_HTML: &str = include_str!("dashboard.html");

mod art {
    use std::path::{Path, PathBuf};

    /// (file name, contents) of the pictures in assets/art/, listed by build.rs.
    const BUILT_IN: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/art.rs"));

    fn kind(name: &str) -> Option<&'static str> {
        match name.rsplit_once('.')?.1 {
            "jpg" => Some("image/jpeg"),
            "png" => Some("image/png"),
            "webp" => Some("image/webp"),
            _ => None,
        }
    }

    fn in_folder(dir: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_str().and_then(kind).is_some() && p.is_file())
            .collect();
        found.sort();
        found
    }

    pub fn count(dir: &Path) -> usize {
        BUILT_IN.len() + in_folder(dir).len()
    }

    pub fn picture(dir: &Path, n: usize) -> Option<(&'static str, Vec<u8>)> {
        if let Some((name, bytes)) = BUILT_IN.get(n) {
            return Some((kind(name)?, bytes.to_vec()));
        }
        let path = in_folder(dir).into_iter().nth(n - BUILT_IN.len())?;
        Some((kind(path.to_str()?)?, std::fs::read(path).ok()?))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn only_pictures_of_the_folder_are_served() {
            let dir = std::env::temp_dir().join(format!("nakama-art-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("a.jpg"), "a").unwrap();
            std::fs::write(dir.join("b.txt"), "secret").unwrap();
            let built = super::BUILT_IN.len();
            assert_eq!(super::count(&dir), built + 1);
            assert_eq!(super::picture(&dir, built), Some(("image/jpeg", b"a".to_vec())));
            assert_eq!(super::picture(&dir, built + 1), None);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// Resident memory, where the OS says (Linux).
fn memory_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
    kb.trim().trim_end_matches("kB").trim().parse::<u64>().ok().map(|kb| kb * 1024)
}

/// What the dashboard's overview and container screens show: the running server's own facts and its last
/// log lines. Secrets are only ever "set" or "not set".
fn status_json(server: &Server) -> String {
    let c = &server.config;
    let secret = |v: &str| if v.is_empty() { "not set" } else { "set" }.to_string();
    let settings: Vec<serde_json::Value> = [
        ("Server name", "MARAUDERS_NAME", c.name.clone()),
        ("Game port", "MARAUDERS_SOCKET_PORT", c.socket_port.to_string()),
        ("Dashboard port", "MARAUDERS_CONSOLE_PORT", c.console_port.to_string()),
        ("Connection helper port", "MARAUDERS_PUNCH_PORT", c.punch_port.to_string()),
        ("Database", "MARAUDERS_DB_DSN", secret(&c.database.dsn)),
        ("Data folder", "MARAUDERS_DATA_DIR", c.data_dir.clone()),
        ("Saves folder", "MARAUDERS_SAVES_DIR", c.saves_dir.clone()),
        ("Log detail", "MARAUDERS_LOG_LEVEL", c.log_level.clone()),
        ("Raid host", "MARAUDERS_RAID_HOST", c.raid_host.clone()),
        ("Raid port", "MARAUDERS_RAID_PORT", c.raid_port.to_string()),
        ("Raid host pool", "MARAUDERS_RAID_HOSTS", c.raid_hosts.clone()),
        ("Admin name", "MARAUDERS_CONSOLE_USER", c.console_user.clone()),
        ("Admin password", "MARAUDERS_CONSOLE_PASSWORD", secret(&c.console_password)),
        ("Admin API key", "MARAUDERS_CONSOLE_API_KEY", secret(&c.console_api_key)),
        ("Raid host key", "MARAUDERS_HOST_API_KEY", secret(&c.host_api_key)),
        ("Steam publisher key", "MARAUDERS_STEAM_PUBLISHER_KEY", secret(&c.steam_publisher_key)),
    ]
    .into_iter()
    .map(|(name, env, value)| serde_json::json!({"name": name, "env": env, "value": value}))
    .collect();
    json(&serde_json::json!({
        "uptime": server.started.elapsed().as_secs(),
        "version": env!("CARGO_PKG_VERSION"),
        "edition": format!("{:?}", c.edition).to_lowercase(),
        "memory": memory_bytes(),
        "accounts": server.accounts.list().len(),
        "server_ai": server.raid_ai.is_some(),
        "settings": settings,
        "log": server.log.recent(),
    }))
}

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
    fn status_needs_an_admin_and_tells_no_secret() {
        let mut cfg = Config::test();
        cfg.console_password = "s3cret-admin-pw".to_string();
        cfg.host_api_key = "s3cret-host-key".to_string();
        let server = Arc::new(Server::boot(cfg));
        let port = spawn(server.clone(), 0).unwrap();
        let get = |token: &str| {
            request(port, &format!("GET /console/status HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\n\r\n"))
        };
        assert_eq!(status_of(&get("nope")), 401);
        let admin = server.console.login("admin", "s3cret-admin-pw").unwrap();
        server.log.warn("a line for the page");
        let ok = get(&admin);
        assert_eq!(status_of(&ok), 200);
        assert!(!body_of(&ok).contains("s3cret"), "{ok}");
        let v: serde_json::Value = serde_json::from_str(body_of(&ok)).unwrap();
        assert!(v["log"].as_array().unwrap().iter().any(|l| l["text"] == "a line for the page"));
        assert!(server.console.audit_log(&admin).unwrap().iter().all(|e| e.action == "audit_log"));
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
