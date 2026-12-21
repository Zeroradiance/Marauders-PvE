//! Minimal HTTP/1.1 listener for the client port (the one port Nakama serves
//! REST + websocket from). Routes mirror Nakama's REST surface:
//! `/v2/rpc/{id}` (GET+POST) and `/v2/account/{provider}`. The websocket
//! upgrade hangs off this same listener.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

use nakama_auth::Provider;
use nakama_runtime::CallContext;

use crate::Server;

/// Bind the client port and serve connections on a thread until process exit.
pub fn spawn(server: Arc<Server>, port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    server.log.info(&format!("client port (http api + websocket) listening on {}", listener.local_addr()?));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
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
    Ok(())
}

struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .find_map(|pair| pair.split_once('=').and_then(|(k, v)| (k == key).then_some(v)))
}

fn read_request(reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<Request>> {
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

fn respond(stream: &mut TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        _ => "Not Found",
    };
    let resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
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
    let mut reader = BufReader::new(stream.try_clone()?);
    let req = match read_request(&mut reader)? {
        Some(r) => r,
        None => return Ok(()),
    };
    server.metrics.inc("http_requests");

    // status / health
    if req.method == "GET" && (req.path == "/" || req.path == "/health") {
        respond(&mut stream, 200, r#"{"status":"ok"}"#);
        return Ok(());
    }

    // authenticate: POST /v2/account/{provider}
    if let Some(provider_name) = req.path.strip_prefix("/v2/account/") {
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
        match server.auth.authenticate(provider, id, username) {
            Ok(session) => respond(&mut stream, 200, &serde_json::to_string(&session).unwrap_or_default()),
            Err(e) => respond(&mut stream, 400, &format!(r#"{{"error":"{}"}}"#, e)),
        }
        return Ok(());
    }

    // RPC: GET/POST /v2/rpc/{id}
    if req.path.starts_with("/v2/rpc/") {
        let id = &req.path["/v2/rpc/".len()..];
        let payload: serde_json::Value =
            serde_json::from_slice(&req.body).unwrap_or(serde_json::Value::Null);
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
            Ok(payload) => respond(&mut stream, 200, &serde_json::json!({"payload": payload}).to_string()),
            Err(e) => respond(
                &mut stream,
                400,
                &format!(r#"{{"error":"{}","code":{}}}"#, e.message, e.code),
            ),
        };
        return Ok(());
    }

    respond(&mut stream, 404, r#"{"error":"not found"}"#);
    Ok(())
}