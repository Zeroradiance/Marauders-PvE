//! HTTP/2 (h2c) session for the PGOS SDK.
//!
//! Ground truth 2026-12-23 (run36 wire log): the client's nghttp2 stack sends
//! `Upgrade: h2c` on every request and, when the upgrade is honoured, follows
//! it with the real `PRI * HTTP/2.0` preface + SETTINGS + WINDOW_UPDATE. On the
//! HTTP/1.1 answer path it never accepted the auth body and re-died in the auth
//! retry loop; on the h2c answer path it moved on to the next endpoints
//! (/player/set_one_player_kvdata). So the SDK's contract transport is h2c and
//! this module answers it.
//!
//! Scope limits, deliberate:
//! - Request HEADERS blocks are treated as opaque (frame boundaries only). The
//!   endpoint is classified from the plaintext JSON DATA body instead, so no
//!   HPACK decoding (and no Huffman table) is needed.
//! - Responses encode header fields as HPACK literal-without-indexing strings
//!   (no Huffman, no table) — any conforming decoder reads them.
//! - Connection preface / SETTINGS ack / PING ack / WINDOW_UPDATE are handled;
//!   the rest of the spec (flow control, push, priority) is ignored.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::fs::File;

pub const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

const F_DATA: u8 = 0;
const F_HEADERS: u8 = 1;
const F_RST_STREAM: u8 = 3;
const F_SETTINGS: u8 = 4;
const F_PING: u8 = 6;
const F_GOAWAY: u8 = 7;
const F_WINDOW_UPDATE: u8 = 8;
const F_CONTINUATION: u8 = 9;
const F_END_STREAM: u8 = 0x1;
const F_END_HEADERS: u8 = 0x4;

fn frame(ftype: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 9);
    let len = payload.len();
    out.push((len >> 16) as u8);
    out.push((len >> 8) as u8);
    out.push(len as u8);
    out.push(ftype);
    out.push(flags);
    out.extend_from_slice(&stream.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// HPACK literal-without-indexing string field: 0x00 index-0 marker + two
/// non-Huffman length-prefixed strings. Field names/values here are < 128 B.
fn lit(name: &str, value: &str) -> Vec<u8> {
    let mut out = vec![0x00];
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
    out.push(value.len() as u8);
    out.extend_from_slice(value.as_bytes());
    out
}

fn header_block(fields: &[(&str, &str)]) -> Vec<u8> {
    let mut block = Vec::new();
    for (n, v) in fields {
        block.extend_from_slice(&lit(n, v));
    }
    block
}

/// Classify a request from its plaintext JSON body (HEADERS stay opaque).
fn classify(body: &[u8]) -> &'static str {
    let s = String::from_utf8_lossy(body);
    let t = s.trim();
    if s.contains("account_open_id") {
        "/auth/authentication"
    } else if t == "null" || t.is_empty() && body.is_empty() {
        // the dll dials /dsm/describe_battle with body "null"; an empty body
        // on a fresh stream is most likely the same feed dial.
        "/dsm/describe_battle"
    } else if s.contains("group_id") || s.contains("next_offset") {
        "/group/get_group_list"
    } else if s.contains("ticket") {
        "/auth/get_gme_ticket"
    } else {
        "/player/standin" // is_pgos_path true -> generic result-0 body
    }
}

struct Stream {
    id: u32,
    body: Vec<u8>,
    responded: bool,
}

fn take_frame(acc: &mut Vec<u8>) -> Option<(u8, u8, u32, Vec<u8>)> {
    if acc.len() < 9 {
        return None;
    }
    let len = ((acc[0] as usize) << 16) | ((acc[1] as usize) << 8) | acc[2] as usize;
    if acc.len() < 9 + len {
        return None;
    }
    let ftype = acc[3];
    let flags = acc[4];
    let stream = u32::from_be_bytes([acc[5], acc[6], acc[7], acc[8]]) & 0x7fff_ffff;
    let payload = acc.drain(9..9 + len).collect();
    acc.drain(..9);
    Some((ftype, flags, stream, payload))
}

/// Serve one h2c connection. `initial` holds bytes already read (the preface
/// plus whatever frames landed with it). `on_path` lets the caller mirror the
/// 1.1 path's side effects (chrome state, extra logging).
pub fn session(stream: &mut TcpStream, initial: &[u8], log: &Arc<Mutex<File>>, n: u64, on_path: &dyn Fn(&str)) {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(60))).ok();
    stream.set_write_timeout(Some(std::time::Duration::from_secs(5))).ok();
    // our own SETTINGS (empty) — the client waits for a server SETTINGS before
    // it streams HEADERS (run36: preface + SETTINGS + WINDOW_UPDATE, then
    // silence until the upgrade was answered).
    let _ = stream.write_all(&frame(F_SETTINGS, 0, 0, &[]));
    let _ = stream.flush();

    let mut acc = initial.to_vec();
    // The client answers our 101 with the h2c preface; consume it (it may not
    // have landed with `initial`).
    if !acc.starts_with(PREFACE) {
        let mut pre = Vec::new();
        while pre.len() < PREFACE.len() {
            let mut b = [0u8; 8];
            match stream.read(&mut b) {
                Ok(0) => break,
                Ok(k) => pre.extend_from_slice(&b[..k]),
                Err(_) => break,
            }
        }
        if pre != PREFACE {
            let mut out = log.lock().unwrap();
            let _ = writeln!(out, "--- h2 {n} preface MISMATCH {:?}", String::from_utf8_lossy(&pre));
            let _ = out.flush();
            return;
        }
        acc.extend_from_slice(&pre[PREFACE.len()..]);
    } else {
        acc.drain(..PREFACE.len());
    }
    let mut streams: Vec<Stream> = Vec::new();

    fn respond(
        st: &mut Stream,
        stream: &mut TcpStream,
        log: &Arc<Mutex<File>>,
        n: u64,
        on_path: &dyn Fn(&str),
    ) {
        if st.responded {
            return;
        }
        st.responded = true;
        let path = classify(&st.body);
        on_path(path);
        let body = nakama_protocol::pgos::body_for(path);
        let block = header_block(&[
            (":status", "200"),
            ("content-type", "application/json;charset=UTF-8"),
            ("content-length", &body.len().to_string()),
        ]);
        let _ = stream.write_all(&frame(F_HEADERS, F_END_HEADERS, st.id, &block));
        let _ = stream.write_all(&frame(F_DATA, F_END_STREAM, st.id, body.as_bytes()));
        let _ = stream.flush();
        let mut out = log.lock().unwrap();
        let _ = writeln!(out, "--- h2 {n} stream {} path {path} body {} B -> 200", st.id, st.body.len());
        let snippet = String::from_utf8_lossy(&st.body);
        let snippet: String = snippet.chars().take(160).collect();
        let _ = writeln!(out, "--- h2 {n} stream {} req {}", st.id, snippet.replace('\n', " "));
        let _ = out.flush();
    }

    {
        let mut out = log.lock().unwrap();
        let _ = writeln!(out, "--- h2 {n} session open, preface consumed");
        let _ = out.flush();
    }

    loop {
        if let Some((ftype, flags, sid, payload)) = take_frame(&mut acc) {
            {
                let mut out = log.lock().unwrap();
                let _ = writeln!(out, "--- h2 {n} recv type {ftype} flags {flags} stream {sid} len {}", payload.len());
                let _ = out.flush();
            }
            match ftype {
                F_SETTINGS => {
                    if flags & 1 == 0 {
                        let _ = stream.write_all(&frame(F_SETTINGS, 1, 0, &[]));
                        let _ = stream.flush();
                    }
                }
                F_PING => {
                    if flags & 1 == 0 {
                        let _ = stream.write_all(&frame(F_PING, 1, 0, &payload));
                        let _ = stream.flush();
                    }
                }
                F_HEADERS => {
                    streams.push(Stream { id: sid, body: Vec::new(), responded: false });
                    if flags & F_END_STREAM != 0 {
                        if let Some(st) = streams.iter_mut().find(|s| s.id == sid) {
                            respond(st, stream, log, n, on_path);
                        }
                    }
                }
                F_DATA => {
                    if !streams.iter().any(|s| s.id == sid) {
                        streams.push(Stream { id: sid, body: Vec::new(), responded: false });
                    }
                    if let Some(st) = streams.iter_mut().find(|s| s.id == sid) {
                        st.body.extend_from_slice(&payload);
                        if flags & F_END_STREAM != 0 {
                            respond(st, stream, log, n, on_path);
                        }
                    }
                }
                F_RST_STREAM => {
                    // run40 ground truth: the client completes the SETTINGS
                    // exchange then RSTs its stream 1 without ever sending
                    // HEADERS — the error code is the only clue why.
                    let code = if payload.len() >= 4 {
                        u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]])
                    } else {
                        u32::MAX
                    };
                    let name = match code {
                        0 => "NO_ERROR",
                        1 => "PROTOCOL_ERROR",
                        2 => "INTERNAL_ERROR",
                        3 => "FLOW_CONTROL_ERROR",
                        4 => "SETTINGS_TIMEOUT",
                        5 => "STREAM_CLOSED",
                        6 => "FRAME_SIZE_ERROR",
                        7 => "REFUSED_STREAM",
                        8 => "CANCEL",
                        9 => "COMPRESSION_ERROR",
                        10 => "CONNECT_ERROR",
                        11 => "ENHANCE_YOUR_CALM",
                        12 => "INADEQUATE_SECURITY",
                        13 => "HTTP_1_1_REQUIRED",
                        _ => "UNKNOWN",
                    };
                    streams.retain(|s| s.id != sid);
                    let mut out = log.lock().unwrap();
                    let _ = writeln!(out, "--- h2 {n} RST_STREAM stream {sid} code {code} ({name})");
                    let _ = out.flush();
                }
                F_CONTINUATION => {}
                F_WINDOW_UPDATE => {}
                F_GOAWAY => break,
                _ => {}
            }
            // drain fully-responded streams
            streams.retain(|s| !s.responded);
            continue;
        }
        let mut chunk = [0u8; 16384];
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(k) => acc.extend_from_slice(&chunk[..k]),
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_field_shape() {
        let b = lit(":status", "200");
        assert_eq!(b[0], 0x00);
        assert_eq!(b[1], 7);
        assert_eq!(&b[2..9], b":status");
        assert_eq!(b[9], 3);
        assert_eq!(&b[10..], b"200");
    }

    #[test]
    fn classify_routes_bodies() {
        assert_eq!(classify(b"{\"account_open_id\":\"7656\"}"), "/auth/authentication");
        assert_eq!(classify(b"null"), "/dsm/describe_battle");
        assert_eq!(classify(b""), "/dsm/describe_battle");
        assert_eq!(classify(b"{\"group_id\":1000001}"), "/group/get_group_list");
        assert_eq!(classify(b"{\"player_id\":1,\"key\":\"mylook\"}"), "/player/standin");
    }

    #[test]
    fn frame_header_layout() {
        let f = frame(F_HEADERS, F_END_HEADERS, 1, b"ab");
        assert_eq!(f, vec![0, 0, 2, 1, 4, 0, 0, 0, 1, b'a', b'b']);
    }

    #[test]
    fn take_frame_splits_payload() {
        let mut acc = vec![0, 0, 2, 1, 4, 0, 0, 0, 1, b'a', b'b', 0, 0, 4, 1, 0, 0, 0, 0, 1];
        let (t, fl, s, p) = take_frame(&mut acc).unwrap();
        assert_eq!((t, fl, s), (F_HEADERS, F_END_HEADERS, 1));
        assert_eq!(p, b"ab");
        assert_eq!(acc.len(), 9); // second frame header remains, payload incomplete
        assert!(take_frame(&mut acc).is_none());
    }
}