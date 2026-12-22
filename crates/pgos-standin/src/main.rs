//! PGOS stand-in / responder.
//!
//! Offline, scripts/pvemode.py rewrites RaidGame/Binaries/pgos_res/pgos_config.ini so the
//! client's pgos_client.dll dials http://<host>:<port> and ws://<host>:<port> (bridge/pgos_port.txt
//! picks the port, bridge/backend.txt the host). The SDK speaks plain HTTP/1.1 with JSON bodies
//! (captured 2026-12-22: POST /auth/authentication with the Steam account_open_id). Nothing here
//! answered the contract, so the SDK failed definitively and its matchmaking state machine never
//! settled (MODE/REGION "-" UI, no rail).
//!
//! This binary answers the handshake subset from the contract (exe-re-specs/slice30 +
//! pgos-clientapi-endpoints.txt) and logs every request byte for shape iteration. Response bodies
//! are best-guess until the live client confirms them: the SDK's NEXT request is the acceptance
//! signal (auth accepted -> it proceeds to the following endpoints; rejected -> it repeats auth).

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const READ_DEADLINE: Duration = Duration::from_millis(2500);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut port: u16 = 7352;
    let mut log_path = "capture/pgos-probe.log".to_string();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                port = args.get(i + 1).and_then(|p| p.parse().ok()).unwrap_or(port);
                i += 1;
            }
            "--log" => {
                log_path = args.get(i + 1).cloned().unwrap_or(log_path);
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let log = Arc::new(Mutex::new(
        OpenOptions::new().create(true).append(true).open(&log_path).expect("log file"),
    ));
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!("pgos-standin: cannot bind 127.0.0.1:{port}: {e}");
        std::process::exit(1);
    });
    eprintln!("pgos-standin listening on 127.0.0.1:{port}, log {log_path}");
    let seq = Arc::new(AtomicU64::new(0));
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let log = Arc::clone(&log);
                let seq = Arc::clone(&seq);
                thread::spawn(move || handle(s, &log, &seq));
            }
            Err(e) => eprintln!("pgos-standin: accept failed: {e}"),
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Request path -> response body.
///
/// Wire shape recovered 2026-12-22 from the pgos_client.dll decomp (exe-re-specs/extracts/):
/// envelope is {"result": <int>, "message": <str>, "data": {...}} — every HttpResponse<T> ctor
/// defaults result to 200000 (unknown); network errors use 200008. AuthenticationRsp data fields
/// (FUN_18033ccf0): is_first_login bool, player_id int64, player_ticket str, valid_time num,
/// session_id str, websocket_ticket str, voice_app_id str, ban_info obj, account_platform int64.
fn body_for(path: &str) -> String {
    match path {
        "/auth/authentication" => format!(
            "{{\"result\":0,\"message\":\"success\",\"data\":{{\"is_first_login\":true,\"player_id\":1000001,\"player_ticket\":\"offline-player-ticket-1\",\"valid_time\":7200,\"session_id\":\"offline-session-1\",\"websocket_ticket\":\"offline-ws-ticket-1\",\"voice_app_id\":\"0\",\"ban_info\":{{}},\"account_platform\":5}}}}"
        ),
        // Social/matchmaking reads the rail and crew slots make (GetMyInfo/GetMyPresence/
        // GetFriendList/GetReceivedFriendRequests/GetMyGroupList/GetMailBadgeNum/...):
        // empty-but-valid so the client settles on "solo, no friends, no guild" instead of failing.
        _ => "{\"result\":0,\"message\":\"success\",\"data\":{}}".to_string(),
    }
}

fn handle(mut stream: TcpStream, log: &Arc<Mutex<File>>, seq: &AtomicU64) {
    let n = seq.fetch_add(1, Ordering::SeqCst) + 1;
    stream.set_read_timeout(Some(READ_DEADLINE)).ok();
    let mut buf = vec![0u8; 65536];
    let mut got = 0usize;
    loop {
        match stream.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(k) => {
                got += k;
                if got == buf.len() {
                    break;
                }
                stream.set_read_timeout(Some(Duration::from_millis(400))).ok();
            }
            Err(_) => break,
        }
    }
    let raw = String::from_utf8_lossy(&buf[..got]);
    let mut path = "/".to_string();
    let mut method = String::new();
    if let Some(line) = raw.lines().next() {
        let mut it = line.split(' ');
        method = it.next().unwrap_or("").to_string();
        path = it.next().unwrap_or("/").to_string();
    }
    let stamp = now_unix();
    {
        let mut out = log.lock().unwrap();
        let _ = writeln!(out, "--- conn {n} unix {stamp} {method} {path} bytes {got}");
        let _ = out.write_all(&buf[..got]);
        if !buf[..got].ends_with(b"\n") {
            let _ = out.write_all(b"\n");
        }
        let _ = out.flush();
    }
    let body = body_for(&path.split('?').next().unwrap_or(&path));
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json;charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.set_write_timeout(Some(Duration::from_millis(2000))).ok();
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}