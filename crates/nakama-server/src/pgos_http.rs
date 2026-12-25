//! PGOS seam on the client port: the offline client's pgos_client.dll dials the
//! house's PGOS stand-in (scripts/pvemode.py points pgos_config.ini at this
//! server). The wire contract lives in nakama_protocol::pgos so the lite
//! responder binary (pgos-standin) and the full server answer identically.

use crate::accounts::AccountError;
use std::net::TcpStream;

use nakama_protocol::pgos;

use crate::accounts::Accounts;
use crate::http::{Request, header, respond};
use crate::Server;

pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let path = req.path.split('?').next().unwrap_or(&req.path);
    if !pgos::is_pgos_path(path) {
        return false;
    }
    server.log.info(&format!("pgos {} {}", req.method, path));
    server.metrics.inc("pgos_requests");
    let (status, body) = answer(&server.accounts, path, header(&req.headers, "x-pve-token"));
    respond(stream, status, &body);
    true
}

/// The body for `path` as the token's account. With no token, the signed-out player; with a token that is no
/// longer good, a refusal (the stand-in then answers as signed out).
fn answer(accounts: &Accounts, path: &str, token: Option<&str>) -> (u16, String) {
    match token.map(|t| accounts.player_for(t)) {
        None => (200, pgos::body_for(path)),
        Some(Ok(p)) => (200, pgos::body_for_player(path, p.number, &p.username)),
        Some(Err(e @ AccountError::Unavailable)) => (503, serde_json::json!({"error": e.to_string()}).to_string()),
        Some(Err(e)) => (401, serde_json::json!({"error": e.to_string()}).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nakama_storage::StorageService;
    use std::sync::Arc;

    #[test]
    fn the_token_decides_who_you_are() {
        let a = Accounts::new(Arc::new(StorageService::new()));
        let (p, token) = a.register("Bob", "password1").unwrap();
        let path = "/player/get_player_detail";
        assert!(answer(&a, path, None).1.contains("1000001"));
        let (status, body) = answer(&a, path, Some(&token));
        assert_eq!(status, 200);
        assert!(body.contains("\"Bob\"") && body.contains("1000101"), "{body}");
        a.set_disabled(&p.id, true).unwrap();
        assert_eq!(answer(&a, path, Some(&token)).0, 401);
        assert_eq!(answer(&a, path, Some("made-up")).0, 401);
    }
}