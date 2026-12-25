//! Minimal HTTP/1.1 listener for the client port (the one port Nakama serves
//! REST + websocket from). Routes mirror Nakama's REST surface:
//! `/v2/rpc/{id}` (GET+POST) and `/v2/account/{provider}`. The websocket
//! upgrade hangs off this same listener.

use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use nakama_auth::Provider;
use nakama_runtime::CallContext;

use crate::{ws, Server};

/// Bind the client port and serve connections on a thread until process exit.
/// Returns the bound port (pass 0 to let the OS pick, for tests).
pub fn spawn(server: Arc<Server>, port: u16) -> std::io::Result<u16> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    let bound = listener.local_addr()?.port();
    server.log.info(&format!("client port (http api + websocket) listening on {}", listener.local_addr()?));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    // pair the no-bytes close with its open time: is the silent
                    // socket held from the auth burst (waiting for a server
                    // greeting) or a late probe?
                    if let Ok(peer) = stream.peer_addr() {
                        server.log.info(&format!("client port: socket open from {peer}"));
                    }
                    let srv = server.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = handle(stream, srv.clone()) {
                            srv.log.debug(&format!("connection error: {}", e));
                        }
                    });
                }
                Err(_) => break,
            }
        }
    });
    Ok(bound)
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

pub(crate) fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// An RPC's argument. Nakama's HTTP form sends it as a JSON string holding the JSON; a bare object is
/// taken too.
fn rpc_argument(body: &[u8]) -> serde_json::Value {
    match serde_json::from_slice(body).unwrap_or(serde_json::Value::Null) {
        serde_json::Value::String(text) => serde_json::from_str(&text).unwrap_or(serde_json::Value::String(text)),
        value => value,
    }
}

pub(crate) fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .find_map(|pair| pair.split_once('=').and_then(|(k, v)| (k == key).then_some(v)))
}

pub(crate) fn read_request<R: Read>(reader: &mut BufReader<R>) -> std::io::Result<Option<Request>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.trim_end().splitn(3, ' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();

    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            break;
        }
        let h = h.trim_end().to_string();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_lowercase(), v.trim().to_string()));
        }
    }

    let content_length = header(&headers, "content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target, String::new()),
    };
    Ok(Some(Request { method, path, query, headers, body }))
}

pub(crate) fn respond(stream: &mut TcpStream, status: u16, body: &str) {
    respond_with(stream, status, "application/json", body)
}

/// A picture, or anything else that is not text.
pub(crate) fn respond_bytes(stream: &mut TcpStream, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

pub(crate) fn respond_html(stream: &mut TcpStream, status: u16, body: &str) {
    respond_with(stream, status, "text/html; charset=utf-8", body)
}

fn respond_with(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Not Found",
    };
    let resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        content_type,
        body.as_bytes().len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn provider_of(name: &str) -> Option<Provider> {
    match name {
        "custom" => Some(Provider::Custom),
        "device" => Some(Provider::Device),
        "email" => Some(Provider::Email),
        "steam" => Some(Provider::Steam),
        _ => None,
    }
}

fn handle(stream: TcpStream, server: Arc<Server>) -> std::io::Result<()> {
    let mut stream = stream;
    // First-byte probe (exp11): a realtime client speaking TLS sits in read_line
    // with no newline — the ClientHello would stall in the buffer unlogged. Peek
    // what actually lands before the silent path decides it saw nothing.
    let mut first = Vec::new();
    {
        let mut p = stream.try_clone()?;
        p.set_read_timeout(Some(std::time::Duration::from_secs(15))).ok();
        let mut b = [0u8; 64];
        if let Ok(k) = p.read(&mut b) {
            first.extend_from_slice(&b[..k]);
        }
        p.set_read_timeout(None::<std::time::Duration>).ok();
    }
    if !first.is_empty() && !first[0].is_ascii_uppercase() {
        server.log.info(&format!(
            "client port: non-HTTP first bytes from realtime dial: {:02x?}",
            &first[..first.len().min(24)]
        ));
    }
    let mut reader = BufReader::new(
        Read::chain(Cursor::new(first.clone()), stream.try_clone()?),
    );
    let req = match read_request(&mut reader)? {
        Some(r) => r,
        // a socket that opens and closes without speaking HTTP is worth a line during playtests:
        // it's how a TLS handshake attempt or a dropped realtime socket shows up here
        None => {
            server.log.info("client port: connection closed with no bytes");
            return Ok(());
        }
    };
    server.metrics.inc("http_requests");
    // request line log: playtest visibility — every client attempt lands in the server log
    server.log.info(&format!(
        "http {} {}{}",
        req.method,
        req.path,
        if req.query.is_empty() { String::new() } else { format!("?{}", req.query) }
    ));

    // websocket upgrade on the same client port (Nakama serves REST + WS from one port)
    let upgrade = header(&req.headers, "upgrade").unwrap_or("").to_lowercase();
    if upgrade == "websocket" {
        // playtest telemetry: the client's exact handshake headers — subprotocol
        // negotiation is a suspect for the post-101 send-side silence
        server.log.info(&format!("ws upgrade headers: {:?}", req.headers));
        let key = match header(&req.headers, "sec-websocket-key") {
            Some(k) if !k.is_empty() => k.to_string(),
            _ => {
                respond(&mut stream, 400, r#"{"error":"missing sec-websocket-key"}"#);
                return Ok(());
            }
        };
        ws::write_handshake(&mut stream, &key)?;
        let token = query_param(&req.query, "token");
        return ws::handle_upgrade(stream, server, token);
    }

    // status / health
    if req.method == "GET" && (req.path == "/" || req.path == "/health") {
        respond(&mut stream, 200, r#"{"status":"ok"}"#);
        return Ok(());
    }

    // the oracle's load-balancer healthcheck (api.proto Healthcheck → Empty).
    if req.method == "GET" && req.path == "/healthcheck" {
        respond(&mut stream, 200, "{}");
        return Ok(());
    }

    // authenticate: POST /v2/account/{provider}
    if let Some(provider_name) = req.path.strip_prefix("/v2/account/") {
        // Only single-segment provider paths are authenticate calls. Deeper
        // /v2/account/... paths (account/session/refresh) belong to other
        // surfaces, so they fall through to the native handlers below. The
        // bare `link`/`unlink` segments are the generic link/unlink routes,
        // not providers, so they fall through too. The canonical
        // `authenticate` segment (the game's real menu path) belongs to the
        // account surface, so it falls through too.
        if !provider_name.contains('/')
            && provider_name != "link"
            && provider_name != "unlink"
            && provider_name != "authenticate"
        {
            let provider = match provider_of(provider_name) {
                Some(p) => p,
                None => {
                    respond(&mut stream, 400, r#"{"error":"unknown provider"}"#);
                    return Ok(());
                }
            };
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or(serde_json::json!({}));
            let id = body.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let username = body.get("username").and_then(|v| v.as_str());
            let token = body.get("token").and_then(|v| v.as_str());
            // The game client sends a Steam auth ticket in "token"; offline/dev
            // clients present a plain id in "id".
            let result = match (provider, token) {
                (Provider::Steam, Some(t)) if !t.is_empty() => server.auth.authenticate_steam(t, username),
                _ => server.auth.authenticate(provider, id, username),
            };
            match result {
                Ok(session) => respond(&mut stream, 200, &serde_json::to_string(&session).unwrap_or_default()),
                Err(e) => respond(&mut stream, 400, &format!(r#"{{"error":"{}"}}"#, e)),
            }
            return Ok(());
        }
    }

    // native account surface (oracle api_account.go / api_authenticate.go:
    // the canonical /v2/account/authenticate/... routes + Get/Update/DeleteAccount)
    let save = &server.config.save_state_path;
    if !save.is_empty() && req.path == "/v2/rpc/masterstartfunction" {
        crate::raid::Raid::new(std::path::Path::new(save)).lobby();
    }
    if !save.is_empty() && crate::raid::is_host_login(&req.path, &req.query, &server.config.host_steam_id) {
        crate::raid::Raid::new(std::path::Path::new(save)).give_back();
    }
    if crate::account_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // RPC: GET/POST /v2/rpc/{id}
    if req.path.starts_with("/v2/rpc/") {
        let id = &req.path["/v2/rpc/".len()..];
        let payload = rpc_argument(&req.body);
        let token = query_param(&req.query, "token")
            .map(|s| s.to_string())
            .or_else(|| {
                header(&req.headers, "authorization")
                    .and_then(|v| v.strip_prefix("Bearer ").map(|s| s.to_string()))
            });
        let ctx = match token.as_deref() {
            Some(tok) => server
                .auth
                .session(tok)
                .map(|s| CallContext {
                    user_id: s.user_id,
                    username: s.username,
                    session_id: tok.to_string(),
                    ..Default::default()
                })
                .unwrap_or_default(),
            None => CallContext::anonymous(),
        };
        match server.runtime.execute_rpc(&ctx, id, payload) {
            // api.Rpc.payload is a string; the game's client refuses anything else.
            Ok(payload) => respond(&mut stream, 200, &serde_json::json!({"payload": payload.to_string()}).to_string()),
            Err(e) => respond(
                &mut stream,
                400,
                &format!(r#"{{"error":"{}","code":{}}}"#, e.message, e.code),
            ),
        };
        return Ok(());
    }

    // native IAP surface (oracle api_purchase.go / api_subscription.go)
    if crate::iap_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native tournament surface (oracle api_tournament.go)
    if crate::tournament_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native leaderboard surface (oracle api_leaderboard.go)
    if crate::leaderboard_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native notification surface (oracle api_notification.go)
    if crate::notification_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native friend surface (oracle api_friend.go)
    if crate::friend_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native group surface (oracle api_group.go)
    if crate::group_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native event surface (oracle api_event.go)
    if crate::event_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native user surface (oracle api_user.go)
    if crate::user_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native storage surface (oracle api_storage.go)
    if crate::storage_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native session surface (oracle api_session.go: refresh + logout)
    if crate::session_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native link/unlink surface (oracle api_link.go / api_unlink.go)
    if crate::link_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native channel surface (oracle api_channel.go: ListChannelMessages)
    if crate::channel_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native matchmaker stats surface (oracle api_matchmaker.go)
    if crate::matchmaker_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native party list surface (oracle api_party.go)
    if crate::party_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // native match list surface (oracle api_match.go)
    if crate::match_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // raid-AI host API (raid host / PvEBridge wire surface, key-guarded)
    if crate::raid_ai_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // saves API (dedicated-mode save authority: fetch/upload profile state)
    if crate::saves_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // player accounts (the launcher's sign up / sign in)
    if crate::pve_account_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    // PGOS social-backend seam (offline client's pgos_client.dll dialing the
    // house stand-in instead of Tencent PGOS)
    if crate::pgos_http::handle(&req, &server, &mut stream) {
        return Ok(());
    }

    respond(&mut stream, 404, r#"{"error":"not found"}"#);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use nakama_protocol::Envelope;
    use std::io::{BufRead, Write};
    use std::net::TcpStream;

    fn call(port: u16, request: String, body: &str) -> serde_json::Value {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let request = format!("{request}Content-Length: {}\r\n\r\n{body}", body.len());
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    /// As the game's client talks: the RPC argument is a JSON string (as captured
    /// from it, `"{\"arrayIn\":[...]}"`), and the reply's `payload` must be one too.
    #[test]
    fn rpc_arguments_and_replies_are_json_strings() {
        let server = Arc::new(Server::boot(Config::test()));
        let port = spawn(server, 0).unwrap();
        let signed_in = call(
            port,
            "POST /v2/account/authenticate/steam?create=true&username=1 HTTP/1.1\r\nConnection: close\r\n".into(),
            r#"{"token":"x"}"#,
        );
        let token = signed_in["token"].as_str().unwrap();
        let arguments = serde_json::json!({"arrayIn": [{"stat": "Deaths", "amount": 1}]}).to_string();
        let reply = call(
            port,
            format!("POST /v2/rpc/statChangeArray HTTP/1.1\r\nConnection: close\r\nAuthorization: Bearer {token}\r\n"),
            &serde_json::Value::String(arguments).to_string(),
        );
        let payload = reply["payload"].as_str().expect("payload is a string");
        let account: serde_json::Value = serde_json::from_str(payload).unwrap();
        assert_eq!(account["metadata"]["Deaths"], 1);
    }

    /// Live test: real TCP connection, real RFC 6455 handshake, masked client
    /// frame in, unmasked server frame out through the message router.
    #[test]
    fn websocket_upgrade_routes_channel_join() {
        let server = Arc::new(Server::boot(Config::test()));
        let port = spawn(server, 0).unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();

        let req = "GET /?token=none HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
        stream.write_all(req.as_bytes()).unwrap();

        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        assert!(status_line.contains("101"), "handshake failed: {}", status_line);
        loop {
            let mut h = String::new();
            reader.read_line(&mut h).unwrap();
            if h.trim().is_empty() {
                break;
            }
        }

        // masked text frame: channel join on crew-1 (op 8)
        let payload = serde_json::json!({"cid": "1", "code": 8, "payload": {"channel": "crew-1"}}).to_string();
        let mask = [0x01, 0x02, 0x03, 0x04];
        let mut frame = vec![0x81u8, 0x80 | (payload.len() as u8)];
        frame.extend_from_slice(&mask);
        for (i, b) in payload.as_bytes().iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        stream.write_all(&frame).unwrap();

        // server pushes the NRtClient handshake (binary frame) right after the
        // 101, then answers with the routed text frame — skip anything binary.
        let mut body = Vec::new();
        loop {
            let mut head = [0u8; 2];
            reader.read_exact(&mut head).unwrap();
            let op = head[0] & 0x0f;
            let mut len = (head[1] & 0x7f) as usize;
            if len == 126 {
                let mut e = [0u8; 2];
                reader.read_exact(&mut e).unwrap();
                len = u16::from_be_bytes(e) as usize;
            }
            body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            if op == 0x1 {
                break;
            }
        }
        let env: Envelope = serde_json::from_slice(&body).unwrap();
        assert_eq!(env.cid, "1");
        assert_eq!(env.code, 1); // join ack
        assert_eq!(
            env.payload.as_ref().and_then(|p| p.get("joined")).and_then(|j| j.as_str()),
            Some("crew-1")
        );
    }
}