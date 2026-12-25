//! Playtest smoke: replays the game client's real request sequence (the one
//! the offline logs record) against a running server and checks every answer.
//!
//! Usage: `cargo run --bin playtest_smoke -- [http://host:port]`
//! (default http://127.0.0.1:7350 — the port pvenet redirects the game to).
//! Exit code 0 = every step answered as the game expects.
//!
//! The sequence mirrors backend/server.log from the Python stand-in era:
//! steam authenticate -> account -> storage write -> storage lists ->
//! masterstartfunction -> statChangeArray -> getbuildinfo -> leaderboard.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::Value;

struct Step {
    name: String,
    ok: bool,
    detail: String,
}

fn request(base: &str, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (u16, Value, String) {
    let url = base.trim_start_matches("http://");
    let (host, port) = match url.split_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(80)),
        None => (url.to_string(), 80),
    };
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    if let Some(token) = token {
        req.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    let body_bytes = body.map(|b| serde_json::to_vec(&b).unwrap_or_default());
    if let Some(bytes) = &body_bytes {
        req.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", bytes.len()));
    }
    req.push_str("\r\n");

    let mut stream = match TcpStream::connect((host.as_str(), port)) {
        Ok(s) => s,
        Err(e) => return (0, Value::Null, format!("connect failed: {e}")),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    if stream.write_all(req.as_bytes()).and_then(|_| match &body_bytes {
        Some(bytes) => stream.write_all(bytes),
        None => Ok(()),
    }).is_err() {
        return (0, Value::Null, "write failed".to_string());
    }
    let mut raw = Vec::new();
    if stream.read_to_end(&mut raw).is_err() {
        return (0, Value::Null, "read failed".to_string());
    }
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let json = serde_json::from_str(body).unwrap_or(Value::Null);
    (status, json, body.to_string())
}

fn check(name: &str, cond: bool, detail: String) -> Step {
    Step { name: name.to_string(), ok: cond, detail }
}

fn unwrap_payload(reply: &serde_json::Value) -> serde_json::Value {
    serde_json::from_str(reply["payload"].as_str().unwrap_or("")).unwrap_or_default()
}

fn main() {
    let base = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "http://127.0.0.1:7350".to_string());
    println!("playtest smoke against {base}");

    let mut steps: Vec<Step> = Vec::new();

    let (status, _, detail) = request(&base, "GET", "/healthcheck", None, None);
    steps.push(check("healthcheck", status == 200, detail));

    let steam_id = "76561198999999999";
    let (status, session, detail) = request(
        &base,
        "POST",
        &format!("/v2/account/authenticate/steam?create=true&username={steam_id}"),
        None,
        Some(serde_json::json!({"id": steam_id})),
    );
    let token = session.get("token").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let user_id = session.get("user_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    steps.push(check(
        "steam authenticate (offline path)",
        status == 200 && !token.is_empty(),
        format!("status {status}, {detail}"),
    ));

    let (status, account, _) = request(&base, "GET", "/v2/account", Some(&token), None);
    steps.push(check(
        "get account",
        status == 200 && account["user"]["id"].as_str() == Some(user_id.as_str()),
        format!("status {status}"),
    ));

    let write_body = serde_json::json!({"objects": [{
        "collection": "playerstats",
        "key": "cash",
        "value": {"value": "65000"},
        "permission_read": true,
        "permission_write": true,
    }]});
    let (status, acks, detail) = request(&base, "PUT", "/v2/storage", Some(&token), Some(write_body));
    steps.push(check(
        "storage write (playerstats/cash)",
        status == 200 && acks["acks"].as_array().map(|a| a.len() == 1).unwrap_or(false),
        format!("status {status}, {detail}"),
    ));

    let (status, _, _) = request(
        &base,
        "GET",
        &format!("/v2/storage/inventory?limit=100&user_id={user_id}"),
        Some(&token),
        None,
    );
    steps.push(check("list storage (inventory)", status == 200, format!("status {status}")));

    let (status, _, _) = request(&base, "GET", "/v2/storage/public?limit=100&user_id=", Some(&token), None);
    steps.push(check("list storage (public)", status == 200, format!("status {status}")));

    let (status, resp, _) = request(
        &base,
        "GET",
        "/v2/rpc/masterstartfunction?id=masterstartfunction",
        Some(&token),
        None,
    );
    // The RPC surface wraps results in {"payload": "<json>"} (the client unwraps).
    let profile = unwrap_payload(&resp);
    let stats = profile["playerstats"].as_array();
    let cash = stats
        .into_iter()
        .flatten()
        .any(|s| s["key"] == "cash" && s["value"]["value"] == "65000");
    steps.push(check(
        "masterstartfunction carries the profile",
        status == 200 && cash,
        format!("status {status}"),
    ));

    let (status, resp, _) = request(
        &base,
        "POST",
        "/v2/rpc/statChangeArray",
        Some(&token),
        Some(serde_json::json!({"arrayIn": [{"stat": "cash", "amount": 500}]})),
    );
    let synced = unwrap_payload(&resp);
    steps.push(check(
        "statChangeArray accumulates",
        status == 200 && synced["metadata"]["cash"] == 500,
        format!("status {status}"),
    ));

    let (status, resp, _) = request(&base, "POST", "/v2/rpc/getbuildinfo", Some(&token), None);
    let build = unwrap_payload(&resp);
    steps.push(check(
        "getbuildinfo (misspelled key kept)",
        status == 200 && build["branch"]["maintenence"] == false,
        format!("status {status}"),
    ));

    for board in ["TotalSP", "TotalXP"] {
        let (status, _, _) = request(
            &base,
            "POST",
            &format!("/v2/leaderboard/{board}"),
            Some(&token),
            Some(serde_json::json!({"score": 9, "subscore": 0, "metadata": "", "operator": 0})),
        );
        steps.push(check(
            &format!("leaderboard write {board}"),
            status == 200,
            format!("status {status}"),
        ));
    }

    let mut failed = 0;
    for step in &steps {
        println!("[{}] {} — {}", if step.ok { "PASS" } else { "FAIL" }, step.name, step.detail);
        if !step.ok {
            failed += 1;
        }
    }
    println!(
        "{} of {} steps passed",
        steps.len() - failed,
        steps.len()
    );
    if failed > 0 {
        std::process::exit(1);
    }
}