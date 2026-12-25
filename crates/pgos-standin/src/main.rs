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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod avatar;
mod forward;
mod kvdata;
mod h2;

const READ_DEADLINE: Duration = Duration::from_millis(2500);

// RFC6455 WebSocket handshake, hand-rolled (no sha1/base64 crates in the lock):
// the SDK's PersistentConn::Impl::WsConnect (pgos_client.dll persistent_conn.cpp)
// dials /wsproxy?player_id=..&player_session=..&websocket_ticket=.. after a
// result==0 auth rsp; without a real 101 the persistent conn never comes up and
// the social subsystem (group poll, rail, pings, friends) never initializes.
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

fn sha1(input: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, wslot) in w.iter_mut().take(16).enumerate() {
            *wslot = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for trip in data.chunks(3) {
        let b = [
            trip[0],
            trip.get(1).copied().unwrap_or(0),
            trip.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if trip.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if trip.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn header_value(raw: &str, name: &str) -> Option<String> {
    raw.lines().skip(1).find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.eq_ignore_ascii_case(name)
            .then(|| v.trim().to_string())
    })
}

/// Display state for the mod's chrome settle (bridge/chrome_state.json): the guild-bar label,
/// mode and region our backend declares. Written at startup and re-written whenever the client
/// talks on the group lane, so the mod's widgets are fed from the backend, not hardcoded client
/// values (Fika pattern: client mod handles chrome, server supplies the data).
fn write_chrome_state() {
    let body = r#"{"guild_label":"FREEBOOTER","mode":"STANDARD MODE","region":0}"#;
    if let Ok(mut f) = File::create("bridge/chrome_state.json") {
        let _ = f.write_all(body.as_bytes());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut port: u16 = 7352;
    let mut log_path = "capture/pgos-probe.log".to_string();
    let (mut server, mut token_file) = (String::new(), String::new());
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
            "--server" => {
                server = args.get(i + 1).cloned().unwrap_or_default();
                i += 1;
            }
            "--token-file" => {
                token_file = args.get(i + 1).cloned().unwrap_or_default();
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    if !server.is_empty() && !token_file.is_empty() {
        eprintln!("pgos-standin: asking {server} who the player is");
        forward::configure(server, token_file.into());
    }
    let _ = avatar::PORT.set(port);
    let log = Arc::new(Mutex::new(
        OpenOptions::new().create(true).append(true).open(&log_path).expect("log file"),
    ));
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!("pgos-standin: cannot bind 127.0.0.1:{port}: {e}");
        std::process::exit(1);
    });
    eprintln!("pgos-standin listening on 127.0.0.1:{port}, log {log_path}");
    write_chrome_state();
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

/// Header-block end + Content-Length once the blank line is seen, so handle()
/// can answer as soon as the body lands instead of waiting out the read deadline.
fn scan_headers(buf: &[u8]) -> Option<(usize, usize)> {
    let pos = buf.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let head = String::from_utf8_lossy(&buf[..pos]).to_lowercase();
    let clen = head
        .lines()
        .find(|l| l.starts_with("content-length:"))?
        .split(':')
        .nth(1)?
        .trim()
        .parse::<usize>()
        .ok()?;
    Some((pos, clen))
}

/// Pull a `"key":"value"` string out of a raw request body (probe helper).
fn json_str_field(raw: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = raw.find(&pat)? + pat.len();
    let end = raw[start..].find('"')? + start;
    Some(raw[start..end].to_string())
}

/// Gzip member with STORED (uncompressed) deflate blocks — valid on any
/// inflater, no dep. Enough for the bisection probe.
fn gzip_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0, 0xff];
    let mut i = 0;
    while i < data.len() {
        let n = (data.len() - i).min(65535);
        out.push(0); // BFINAL=0 BTYPE=00 (stored)
        out.push((n & 0xff) as u8);
        out.push((n >> 8) as u8);
        out.push(!((n & 0xff) as u8));
        out.push(!((n >> 8) as u8));
        out.extend_from_slice(&data[i..i + n]);
        i += n;
    }
    out.push(1); // final empty stored block: BFINAL=1, BTYPE=00, LEN=0
    out.push(0);
    out.push(0);
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// The wire contract lives in nakama-protocol (nakama_protocol::pgos) so the full
// server (nakama-server's pgos_http) and this lite responder answer identically.

fn handle(mut stream: TcpStream, log: &Arc<Mutex<File>>, seq: &AtomicU64) {
    let n = seq.fetch_add(1, Ordering::SeqCst) + 1;
    stream.set_read_timeout(Some(READ_DEADLINE)).ok();
    let mut buf = vec![0u8; 65536];
    let mut got = 0usize;
    let mut body_span = None; // (header_end, content_length) once headers parsed
    loop {
        // Answer the moment the full body has landed ONLY with PGOS_STANDIN_FAST=1. The 2.5s
        // deadline wait is the OLD (pre-1baca08e) behavior and the one the wire log's only
        // progressing sessions saw; default back to it while bisecting the auth stall.
        if let Some((hend, clen)) = body_span {
            if got >= hend + clen && std::env::var_os("PGOS_STANDIN_FAST").is_some() {
                break;
            }
        }
        match stream.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(k) => {
                got += k;
                if got == buf.len() {
                    break;
                }
                if body_span.is_none() {
                    body_span = scan_headers(&buf[..got]);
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
    let raw_str = String::from_utf8_lossy(&buf[..got]).to_string();
    let ws_key = header_value(&raw_str, "Sec-WebSocket-Key");
    {
        let mut out = log.lock().unwrap();
        let kind = if ws_key.is_some() { "ws" } else { "conn" };
        let _ = writeln!(out, "--- {kind} {n} unix {stamp} {method} {path} bytes {got}");
        let _ = out.write_all(&buf[..got]);
        if !buf[..got].ends_with(b"\n") {
            let _ = out.write_all(b"\n");
        }
        let _ = out.flush();
    }
    // Real h2c: the nghttp2 client's preface lands as the first bytes of the
    // connection (run36 ground truth). Answer it with a full HTTP/2 session.
    if buf[..got].starts_with(h2::PREFACE) {
        h2::session(&mut stream, &buf[..got], log, n, &|p: &str| {
            if p.contains("group") {
                write_chrome_state();
            }
        });
        return;
    }
    if let Some(key) = ws_key {
        ws_handle(stream, &key, log, n);
        return;
    }
    // The client's nghttp2 stack sends `Upgrade: h2c` on every request but never
    // completes the upgrade (run40/41 and the 2026-12-24 GBE boots: after SETTINGS/ACK
    // the client RST_STREAMs stream 1 with code 5 and never sends HEADERS), so an honest
    // 101 just kills the exchange and the SDK retries auth forever. Per RFC 7540 §3.2 any
    // non-101 answer is a normal answer to the original HTTP/1.1 request, so the default
    // answers HTTP/1.1 200 bodies; PGOS_STANDIN_H2C=1 re-enables the upgrade probe.
    if std::env::var_os("PGOS_STANDIN_H2C").is_some()
        && header_value(&raw_str, "Upgrade").as_deref() == Some("h2c")
    {
        let _ = stream.write_all(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: h2c\r\nConnection: Upgrade\r\nHTTP2-Settings: \r\n\r\n",
        );
        let _ = stream.flush();
        h2::session(&mut stream, &[], log, n, &|p: &str| {
            if p.contains("group") {
                write_chrome_state();
            }
        });
        return;
    }
    let body_path = path.split('?').next().unwrap_or(&path).to_string();
    if method == "GET" && body_path.starts_with(avatar::PATH) {
        let steam_id = std::fs::read_to_string("config/player_id.txt").unwrap_or_default();
        let image = avatar::image(&body_path, &forward::you_id(), steam_id.trim(), &avatar::steam_dirs());
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", image.len());
        stream.set_write_timeout(Some(Duration::from_millis(2000))).ok();
        let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&image));
        return;
    }
    if body_path.contains("group") {
        write_chrome_state();
    }
    let request_body = raw_str.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    static KVDATA: std::sync::OnceLock<kvdata::Store> = std::sync::OnceLock::new();
    let kvdata = KVDATA.get_or_init(|| kvdata::Store::new(kvdata::FILE.into()));
    let mut body = kvdata.answer(&body_path, &raw_str).unwrap_or_else(|| forward::answer(&body_path, request_body));
    // Schema bisection probes (env-gated; default run unchanged):
    // PGOS_STANDIN_ECHO=1 splices the request's identity fields back into the
    // auth response (correlate hypothesis); PGOS_STANDIN_GZIP=1 wraps the body
    // in a gzip member with STORED deflate blocks (no deps) + Content-Encoding.
    if std::env::var_os("PGOS_STANDIN_ECHO").is_some() && body_path.starts_with("/auth/") {
        if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&body) {
            if let Some(data) = v.get_mut("body").and_then(|d| d.as_object_mut()) {
                for key in ["account_open_id", "account_id", "secret_id"] {
                    if let Some(val) = json_str_field(&raw_str, key) {
                        data.insert(key.to_string(), serde_json::Value::String(val));
                    }
                }
                data.insert("server_time".to_string(), serde_json::json!(stamp));
            }
            body = serde_json::to_string(&v).unwrap_or(body);
        }
    }
    let mut encoding = String::new();
    let mut body_raw: Option<Vec<u8>> = None;
    if std::env::var_os("PGOS_STANDIN_GZIP").is_some() {
        let gz = gzip_stored(body.as_bytes());
        encoding = "Content-Encoding: gzip\r\n".to_string();
        body_raw = Some(gz);
    }
    // BISECTION: the Seq/ProtoVersion/SDKVersion echo (edeb0f0f) is REMOVED — unexpected response
    // headers are a prime suspect for the post-restart auth retry loop; the only wire-log sessions
    // that progressed predate the echo. Connection: close restored (present since 719ffcc8).
    let mut extra = String::new();
    let _ = extra;
    let clen = body_raw.as_ref().map_or(body.len(), |g| g.len());
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json;charset=UTF-8\r\n{}{}Content-Length: {}\r\nConnection: close\r\n\r\n",
        extra, encoding, clen
    );
    stream.set_write_timeout(Some(Duration::from_millis(2000))).ok();
    let _ = stream.write_all(head.as_bytes());
    match &body_raw {
        Some(g) => {
            let _ = stream.write_all(g);
        }
        None => {
            let _ = stream.write_all(body.as_bytes());
        }
    }
    let _ = stream.flush();
}

/// The reply to the SDK's keep-alive on its socket: "Key:value" lines, a blank
/// line, then JSON (pgos_client.dll PersistentConn::OnWsMsgReceived).
fn pong_for(frame: &str) -> Option<String> {
    let field = |name: &str| frame.lines().find_map(|l| l.strip_prefix(name)).map(str::trim);
    if field("MsgType:") != Some("ping") {
        return None;
    }
    let seq = field("Seq:")?;
    Some(format!("MsgType:pong\nService:wsproxy\nSeq:{seq}\n\n{{\"interval\":30}}"))
}

/// Complete the RFC6455 handshake, then log (and minimally answer) WS frames.
/// Phase 1 goal is observation: the frame log is the client->server message bank
/// the social RPCs will ride on. Pings are answered; text/binary frames are logged
/// only for now, so the client's own timeouts/retries stay honest.
fn ws_handle(mut stream: TcpStream, key: &str, log: &Arc<Mutex<File>>, n: u64) {
    let mut mat = key.as_bytes().to_vec();
    mat.extend_from_slice(WS_GUID.as_bytes());
    let accept = b64(&sha1(&mat));
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
    let stamp = now_unix();
    {
        let mut out = log.lock().unwrap();
        let _ = writeln!(out, "--- ws {n} unix {stamp} upgraded, accept {accept}");
        let _ = out.flush();
    }
    stream.set_read_timeout(Some(Duration::from_secs(60))).ok();
    // one writer at a time: our replies and the server's live updates share the socket
    let writer = match stream.try_clone() {
        Ok(w) => Arc::new(Mutex::new(w)),
        Err(_) => return,
    };
    let open = Arc::new(AtomicBool::new(true));
    push_updates(Arc::clone(&writer), Arc::clone(&open), Arc::clone(log), n);
    loop {
        let mut hdr = [0u8; 2];
        match stream.read_exact(&mut hdr) {
            Ok(()) => {}
            Err(_) => break,
        }
        let op = hdr[0] & 0x0f;
        let masked = hdr[1] & 0x80 != 0;
        let mut len = (hdr[1] & 0x7f) as u64;
        let mut len_ok = true;
        if len == 126 {
            let mut b = [0u8; 2];
            len_ok = stream.read_exact(&mut b).is_ok();
            len = u16::from_be_bytes(b) as u64;
        } else if len == 127 {
            let mut b = [0u8; 8];
            len_ok = stream.read_exact(&mut b).is_ok();
            len = u64::from_be_bytes(b);
        }
        if !len_ok || len > 1 << 20 {
            break;
        }
        let mut mask = [0u8; 4];
        if masked && stream.read_exact(&mut mask).is_err() {
            break;
        }
        let mut payload = vec![0u8; len as usize];
        if stream.read_exact(&mut payload).is_err() {
            break;
        }
        if masked {
            for (i, byte) in payload.iter_mut().enumerate() {
                *byte ^= mask[i % 4];
            }
        }
        let text = String::from_utf8_lossy(&payload);
        {
            let mut out = log.lock().unwrap();
            let _ = writeln!(out, "--- ws-frame {n} op {op} len {len} :: {text}");
            let _ = out.flush();
        }
        match op {
            0x8 => break,
            0x9 => {
                let mut pong = vec![0x8Au8];
                pong.push(payload.len() as u8);
                pong.extend_from_slice(&payload);
                let _ = writer.lock().unwrap_or_else(|e| e.into_inner()).write_all(&pong);
            }
            0x1 => {
                if let Some(pong) = pong_for(&text) {
                    let _ = writer.lock().unwrap_or_else(|e| e.into_inner()).write_all(&text_frame(&pong));
                }
            }
            _ => {}
        }
    }
    open.store(false, Ordering::SeqCst);
}

/// A server-to-client text frame (RFC6455: not masked).
fn text_frame(text: &str) -> Vec<u8> {
    let len = text.len();
    let mut out = vec![0x81u8];
    if len < 126 {
        out.push(len as u8);
    } else if let Ok(short) = u16::try_from(len) {
        out.push(126);
        out.extend_from_slice(&short.to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(text.as_bytes());
    out
}

/// Ask the server every few seconds what happened (a friend request, say) and tell the game, while it is listening.
fn push_updates(writer: Arc<Mutex<TcpStream>>, open: Arc<AtomicBool>, log: Arc<Mutex<File>>, n: u64) {
    thread::spawn(move || {
        while open.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_secs(2));
            for message in forward::events() {
                if writer.lock().unwrap_or_else(|e| e.into_inner()).write_all(&text_frame(&message)).is_err() {
                    return;
                }
                if let Ok(mut out) = log.lock() {
                    let _ = writeln!(out, "--- ws-push {n} :: {message}");
                }
            }
        }
    });
}

/// Speak enough HTTP/2 (after 101) to observe what the client's nghttp2 stack
/// actually sends: preface, SETTINGS, HEADERS (HPACK), DATA. Frames are logged
/// raw so HPACK support can be written against ground truth.
#[allow(dead_code)]
fn h2c_probe(mut stream: TcpStream, log: &Arc<Mutex<File>>, n: u64) {
    let resp = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: h2c\r\nConnection: Upgrade\r\nHTTP2-Settings: \r\n\r\n";
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
    let stamp = now_unix();
    {
        let mut out = log.lock().unwrap();
        let _ = writeln!(out, "--- h2c {n} unix {stamp} upgraded, probing frames");
        let _ = out.flush();
    }
    stream.set_read_timeout(Some(Duration::from_secs(20))).ok();
    // client connection preface
    let mut preface = [0u8; 24];
    match stream.read_exact(&mut preface) {
        Ok(()) => {
            let ok = &preface == b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";
            let mut out = log.lock().unwrap();
            let _ = writeln!(out, "--- h2c {n} preface {} :: {:?}", if ok { "ok" } else { "MISMATCH" }, preface);
            let _ = out.flush();
        }
        Err(_) => return,
    }
    // our empty SETTINGS, then frame loop
    let _ = stream.write_all(&[0, 0, 0, 0x4, 0, 0, 0, 0, 0]);
    let _ = stream.flush();
    let mut hdr = [0u8; 9];
    loop {
        match stream.read_exact(&mut hdr) {
            Ok(()) => {}
            Err(_) => break,
        }
        let len = ((hdr[0] as u32) << 16 | (hdr[1] as u32) << 8 | hdr[2] as u32) as usize;
        let ftype = hdr[3];
        let flags = hdr[4];
        let stream_id = u32::from_be_bytes([hdr[5], hdr[6], hdr[7], hdr[8]]) & 0x7fff_ffff;
        let mut payload = vec![0u8; len.min(65536)];
        if len > 0 && stream.read_exact(&mut payload).is_err() {
            break;
        }
        {
            let mut out = log.lock().unwrap();
            let _ = writeln!(
                out,
                "--- h2c-frame {n} type {ftype} flags {flags} stream {stream_id} len {len} :: {}",
                payload.iter().take(96).map(|b| format!("{b:02x}")).collect::<String>()
            );
            let _ = out.flush();
        }
        match ftype {
            4 => {
                // SETTINGS: ack
                let _ = stream.write_all(&[0, 0, 0, 4, 1, 0, 0, 0, 0]);
                let _ = stream.flush();
            }
            6 => {
                // PING: ack
                let mut ack = vec![0u8; 17];
                ack[0] = 0; ack[1] = 0; ack[2] = 8;
                ack[3] = 6; ack[4] = 1;
                ack[5..9].copy_from_slice(&stream_id.to_be_bytes());
                ack[9..17].copy_from_slice(&payload[..8.min(payload.len())]);
                let _ = stream.write_all(&ack);
                let _ = stream.flush();
            }
            8 => break,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn sha1_known_vectors() {
        assert_eq!(
            hex(&sha1(b"")),
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn scan_headers_finds_content_length() {
        let req = b"POST /auth/authentication HTTP/1.1\r\nHost: x\r\nContent-Length: 781\r\n\r\n{\"a\":1}";
        let (hend, clen) = scan_headers(req).unwrap();
        assert_eq!(clen, 781);
        assert_eq!(&req[hend - 4..hend], b"\r\n\r\n");
        assert!(scan_headers(b"POST /x HTTP/1.1\r\nHost: x\r\n").is_none());
    }

    #[test]
    fn b64_and_ws_accept_canonical() {
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
        // RFC6455 section 1.3: its own key and its own answer. The game's
        // WebSocket++ drops the connection on any other answer.
        let mut mat = b"dGhlIHNhbXBsZSBub25jZQ==".to_vec();
        mat.extend_from_slice(WS_GUID.as_bytes());
        assert_eq!(b64(&sha1(&mat)), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn long_socket_messages_carry_their_length() {
        assert_eq!(text_frame("hi"), [0x81, 2, b'h', b'i']);
        let long = text_frame(&"x".repeat(300));
        assert_eq!(long[..4], [0x81, 126, 1, 44]);
        assert_eq!(long.len(), 304);
    }

    #[test]
    fn a_ping_on_the_socket_gets_a_pong_with_its_number() {
        let ping = "OS:2\nPlayerId:1000001\nService:wsproxy\nMsgType:ping\nSeq:7";
        assert_eq!(
            pong_for(ping).as_deref(),
            Some("MsgType:pong\nService:wsproxy\nSeq:7\n\n{\"interval\":30}")
        );
        assert_eq!(pong_for("MsgType:chat\nSeq:8"), None);
    }
}
