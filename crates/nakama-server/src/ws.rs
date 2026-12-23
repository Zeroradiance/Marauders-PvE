//! Realtime websocket gateway (RFC 6455) on the client port.
//!
//! Handshake (Sec-WebSocket-Key -> accept), frame codec, and the session loop:
//! client text frames are Nakama `Envelope`s routed through the message router;
//! every router answer goes back out as a text frame. Close/ping/pong handled.
//!
//! sha1 + base64 are implemented here (no external deps) — the handshake only
//! needs them.

use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;

use nakama_protocol::Envelope;

use crate::Server;

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

// --- sha1 ---

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wv) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | ((!b) & d), 0x5A827999),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wv);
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

// --- base64 ---

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn accept_key(key: &str) -> String {
    base64(&sha1(format!("{}{}", key, WS_GUID).as_bytes()))
}

// --- frames ---

#[derive(Debug, PartialEq)]
pub struct Frame {
    pub opcode: u8,
    pub payload: Vec<u8>,
}

pub fn write_text_frame<W: Write>(w: &mut W, payload: &[u8]) -> std::io::Result<()> {
    let mut header = vec![0x81u8]; // FIN + text
    let len = payload.len();
    if len < 126 {
        header.push(len as u8);
    } else if len < 65536 {
        header.push(126);
        header.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        header.push(127);
        header.extend_from_slice(&(len as u64).to_be_bytes());
    }
    w.write_all(&header)?;
    w.write_all(payload)?;
    w.flush()
}

pub fn write_binary_frame<W: Write>(w: &mut W, payload: &[u8]) -> std::io::Result<()> {
    let mut header = vec![0x82u8]; // FIN + binary
    let len = payload.len();
    if len < 126 {
        header.push(len as u8);
    } else if len < 65536 {
        header.push(126);
        header.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        header.push(127);
        header.extend_from_slice(&(len as u64).to_be_bytes());
    }
    w.write_all(&header)?;
    w.write_all(payload)?;
    w.flush()
}

// --- NRtClient protobuf lane (hand-rolled wire codec; offline build, no deps) ---

fn pb_varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn pb_tag(out: &mut Vec<u8>, field: u32, wire: u8) {
    pb_varint(out, ((field as u64) << 3) | wire as u64);
}

fn pb_str(out: &mut Vec<u8>, field: u32, s: &str) {
    pb_tag(out, field, 2);
    pb_varint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn pb_bytes(out: &mut Vec<u8>, field: u32, b: &[u8]) {
    pb_tag(out, field, 2);
    pb_varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

fn pb_bool(out: &mut Vec<u8>, field: u32, b: bool) {
    pb_tag(out, field, 0);
    out.push(b as u8);
}

fn pb_sub(out: &mut Vec<u8>, field: u32, inner: &[u8]) {
    pb_tag(out, field, 2);
    pb_varint(out, inner.len() as u64);
    out.extend_from_slice(inner);
}

/// The frame NRtClient waits for before it starts talking. Must parse as a
/// nakama `Envelope` with the `match_data` oneof case set (field 14,
/// rtapi/realtime.proto) — onTransportMessage (decomp FUN_18018cf90) dispatches
/// on the envelope's oneof field number and drops unknown/empty cases, which is
/// why the first attempt (no oneof set) drew total silence.
pub fn handshake_envelope(user_id: &str, handle: &str, match_id: &str) -> Vec<u8> {
    // UserPresence (realtime.proto): user_id=1, session_id=2, username=3, persistence=4
    let mut presence = Vec::new();
    pb_str(&mut presence, 1, user_id);
    pb_str(&mut presence, 2, "sess-1");
    pb_str(&mut presence, 3, handle);
    pb_bool(&mut presence, 4, true);
    // MatchData: match_id=1, presence=2, op_code=3, data=4, reliable=5
    let mut md = Vec::new();
    pb_str(&mut md, 1, match_id);
    pb_sub(&mut md, 2, &presence);
    pb_bool(&mut md, 5, true);
    // Envelope: cid=1 + oneof match_data=14
    let mut env = Vec::new();
    pb_str(&mut env, 1, "1");
    pb_sub(&mut env, 14, &md);
    env
}

/// Envelope{match=12} describing our one-player lobby match (rtapi/realtime.proto:
/// match_id=1, authoritative=2, size=4, presences=5, self=6).
pub fn match_envelope(user_id: &str, handle: &str, match_id: &str) -> Vec<u8> {
    let mut presence = Vec::new();
    pb_str(&mut presence, 1, user_id);
    pb_str(&mut presence, 2, "sess-1");
    pb_str(&mut presence, 3, handle);
    pb_bool(&mut presence, 4, true);
    let mut m = Vec::new();
    pb_str(&mut m, 1, match_id);
    pb_bool(&mut m, 2, false);
    pb_tag(&mut m, 4, 0);
    pb_varint(&mut m, 1);
    pb_sub(&mut m, 5, &presence);
    pb_sub(&mut m, 6, &presence);
    let mut env = Vec::new();
    pb_str(&mut env, 1, "1");
    pb_sub(&mut env, 12, &m);
    env
}

fn pb_read_varint(buf: &[u8], mut i: usize) -> Option<(u64, usize)> {
    let mut v: u64 = 0;
    let mut shift = 0;
    loop {
        let b = *buf.get(i)?;
        i += 1;
        v |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some((v, i));
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

/// Compact top-level protobuf walk for telemetry: field numbers, varint values,
/// and LEN fields as `len:head` hex. Bounded so a garbage frame can't spin.
pub fn proto_walk(buf: &[u8]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < buf.len() {
        let (tag, ni) = match pb_read_varint(buf, i) {
            Some(x) => x,
            None => {
                parts.push(format!("?tail={}", buf.len() - i));
                break;
            }
        };
        i = ni;
        let field = tag >> 3;
        match (tag & 7) as u8 {
            0 => {
                let (v, ni) = pb_read_varint(buf, i).unwrap_or((0, i));
                i = ni;
                parts.push(format!("f{field}={v}"));
            }
            1 => {
                if i + 8 > buf.len() {
                    break;
                }
                i += 8;
                parts.push(format!("f{field}=f64"));
            }
            2 => {
                let (len, ni) = pb_read_varint(buf, i).unwrap_or((0, i));
                i = ni;
                if len as usize > buf.len() - i {
                    parts.push(format!("f{field}=len{len}!"));
                    break;
                }
                let head = &buf[i..i + 3usize.min(len as usize)];
                parts.push(format!("f{field}=len{len}:{head:02x?}"));
                i += len as usize;
            }
            5 => {
                if i + 4 > buf.len() {
                    break;
                }
                i += 4;
                parts.push(format!("f{field}=f32"));
            }
            w => {
                parts.push(format!("f{field}=wire{w}"));
                break;
            }
        }
        if parts.len() >= 8 {
            parts.push("...".to_string());
            break;
        }
    }
    parts.join(" ")
}

pub fn read_frame<R: Read>(reader: &mut BufReader<R>) -> std::io::Result<Option<Frame>> {
    let mut head = [0u8; 2];
    if reader.read_exact(&mut head).is_err() {
        return Ok(None); // clean end of stream
    }
    let opcode = head[0] & 0x0f;
    let masked = head[1] & 0x80 != 0;
    let mut len = (head[1] & 0x7f) as u64;
    if len == 126 {
        let mut e = [0u8; 2];
        reader.read_exact(&mut e)?;
        len = u16::from_be_bytes(e) as u64;
    } else if len == 127 {
        let mut e = [0u8; 8];
        reader.read_exact(&mut e)?;
        len = u64::from_be_bytes(e);
    }
    let mut mask = [0u8; 4];
    if masked {
        reader.read_exact(&mut mask)?;
    }
    let mut payload = vec![0u8; len as usize];
    reader.read_exact(&mut payload)?;
    if masked {
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
    }
    Ok(Some(Frame { opcode, payload }))
}

// --- handshake + session ---

/// Send the 101 Switching Protocols response.
pub fn write_handshake<W: Write>(w: &mut W, key: &str) -> std::io::Result<()> {
    let accept = accept_key(key);
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept
    );
    w.write_all(resp.as_bytes())?;
    w.flush()
}

/// Serve one websocket session: route envelopes until the client closes.
pub fn handle_upgrade(stream: TcpStream, server: Arc<Server>, token: Option<&str>) -> std::io::Result<()> {
    let user = token
        .and_then(|t| server.auth.session(t).ok())
        .map(|s| s.user_id)
        .unwrap_or_default();
    server.metrics.inc("ws_connections");
    server.log.debug(&format!("websocket session opened for '{}'", user));

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut stream = stream;
    let mut join_replied = false;

    // NRtClient parity: the client sends nothing until the server pushes the
    // match handshake Response (MatchData + match_id + presence self), so send
    // it unprompted right after the 101 (decomp FUN_180186f80 lane).
    let handle = if server.config.host_steam_id.is_empty() {
        "pve-host".to_string()
    } else {
        server.config.host_steam_id.clone()
    };
    let uid = if user.is_empty() { handle.clone() } else { user.clone() };
    let handshake = handshake_envelope(&uid, &handle, "pve-lobby-1");
    server.log.info(&format!(
        "ws pushing NRtClient handshake envelope ({}B): {}",
        handshake.len(),
        proto_walk(&handshake)
    ));
    write_binary_frame(&mut stream, &handshake)?;
    // E1 reverted (boot-16): handshake-only drew zero client frames AND lost the
    // GIFT tab that the 3-push config showed at boot-13, so keep the full probe set.
    let m = match_envelope(&uid, &handle, "pve-lobby-1");
    server.log.info(&format!("ws pushing match envelope ({}B): {}", m.len(), proto_walk(&m)));
    write_binary_frame(&mut stream, &m)?;
    let mut ping = Vec::new();
    pb_sub(&mut ping, 32, &[]);
    server.log.info(&format!("ws pushing ping probe ({}B)", ping.len()));
    write_binary_frame(&mut stream, &ping)?;

    loop {
        let frame = match read_frame(&mut reader)? {
            Some(f) => f,
            None => break,
        };
        // playtest telemetry: every inbound frame lands in the server log so the
        // realtime lane's client behavior (opcode + payload head) is verifiable
        server.log.info(&format!(
            "ws frame op=0x{:x} len={} head={:02x?}",
            frame.opcode,
            frame.payload.len(),
            &frame.payload[..frame.payload.len().min(48)]
        ));
        match frame.opcode {
            0x8 => break, // close
            0x9 => {
                // ping -> pong
                let mut pong = vec![0x8au8];
                pong.push(frame.payload.len() as u8);
                pong.extend_from_slice(&frame.payload);
                stream.write_all(&pong)?;
                stream.flush()?;
            }
            0x1 => {
                // text frame = a Nakama envelope
                let env: Envelope = match serde_json::from_slice(&frame.payload) {
                    Ok(e) => e,
                    Err(e) => {
                        server.log.info(&format!("ws text frame not a JSON envelope: {e}"));
                        continue;
                    }
                };
                for out in server.router.route(&user, env) {
                    let text = serde_json::to_string(&out).unwrap_or_default();
                    write_text_frame(&mut stream, text.as_bytes())?;
                }
            }
            0x2 => {
                // NRtClient protobuf lane: log the wire walk, and answer the
                // first inbound frame (the client's JoinRoom) with the match
                // handshake again — match_data + presence self + presence map.
                server.log.info(&format!("ws protobuf frame walk: {}", proto_walk(&frame.payload)));
                if !join_replied {
                    join_replied = true;
                    let again = handshake_envelope(&uid, &handle, "pve-lobby-1");
                    write_binary_frame(&mut stream, &again)?;
                }
            }
            _ => {} // continuation/close-other frames unused by the spine
        }
    }
    server.log.debug("websocket session closed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn sha1_matches_known_vectors() {
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(&sha1(b"")),
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b"hello"), "aGVsbG8=");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn handshake_accept_matches_rfc_vector() {
        // RFC 6455 section 1.3 example
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn frame_round_trips_unmasked_and_masked() {
        // server frame out (unmasked)
        let mut buf = Vec::new();
        write_text_frame(&mut buf, b"{\"cid\":\"1\"}").unwrap();
        let mut reader = BufReader::new(Cursor::new(buf));
        let frame = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!(frame.opcode, 1);
        assert_eq!(frame.payload, b"{\"cid\":\"1\"}");

        // client frame in (masked) — hand-built
        let payload = b"ping";
        let mask = [0x01, 0x02, 0x03, 0x04];
        let mut masked = Vec::new();
        masked.push(0x81u8);
        masked.push(0x80 | payload.len() as u8);
        masked.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            masked.push(b ^ mask[i % 4]);
        }
        let mut reader = BufReader::new(Cursor::new(masked));
        let frame = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!(frame.payload, payload);
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }
}