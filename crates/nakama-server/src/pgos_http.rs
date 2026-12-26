//! PGOS seam on the client port: the offline client's pgos_client.dll dials the
//! house's PGOS stand-in (scripts/pvemode.py points pgos_config.ini at this
//! server). The wire contract lives in nakama_protocol::pgos so the lite
//! responder binary (pgos-standin) and the full server answer identically.

use crate::accounts::AccountError;
use std::net::TcpStream;

use nakama_protocol::pgos;

use crate::accounts::Accounts;
use crate::pve_friends::Friends;
use crate::http::{Request, header, respond};
use crate::Server;

pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let path = req.path.split('?').next().unwrap_or(&req.path);
    let token = header(&req.headers, "x-pve-token");
    if path == "/pve/events" {
        let (status, body) = events(&server.accounts, &server.pve_friends, token);
        respond(stream, status, &body);
        return true;
    }
    if !pgos::is_pgos_path(path) {
        return false;
    }
    server.log.info(&format!("pgos {} {}", req.method, path));
    server.metrics.inc("pgos_requests");
    let (status, body) = answer(&server.accounts, &server.pve_friends, path, token, &req.body);
    respond(stream, status, &body);
    true
}

fn refusal(e: AccountError) -> (u16, String) {
    let status = if e == AccountError::Unavailable { 503 } else { 401 };
    (status, serde_json::json!({"error": e.to_string()}).to_string())
}

/// The body for `path` as the token's account. With no token, the signed-out player; with a token that is no
/// longer good, a refusal (the stand-in then answers as signed out).
fn answer(accounts: &Accounts, friends: &Friends, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String) {
    match token.map(|t| accounts.player_for(t)) {
        None => (200, pgos::body_for(path)),
        Some(Ok(p)) => {
            let reply = friends.answer(accounts, &p, path, body);
            (200, reply.unwrap_or_else(|| pgos::body_for_player(path, p.number, &p.username)))
        }
        Some(Err(e)) => refusal(e),
    }
}

/// The live updates waiting for the token's player (the stand-in asks every few seconds).
fn events(accounts: &Accounts, friends: &Friends, token: Option<&str>) -> (u16, String) {
    match accounts.player_for(token.unwrap_or_default()) {
        Ok(p) => {
            // asking is the sign of life: the stand-in only does it while the game listens
            friends.beat(accounts, p.number, std::time::Instant::now());
            (200, serde_json::json!({"events": friends.take_events(p.number)}).to_string())
        }
        Err(e) => refusal(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nakama_storage::StorageService;
    use std::sync::Arc;

    #[test]
    fn the_token_decides_who_you_are() {
        let storage = Arc::new(StorageService::new());
        let friends = Friends::new(storage.clone());
        let a = Accounts::new(storage);
        let (p, token) = a.register("Bob", "password1").unwrap();
        let ask = |path: &str, token: Option<&str>| answer(&a, &friends, path, token, b"null");
        let path = "/player/get_player_detail";
        assert!(ask(path, None).1.contains("1000001"));
        let (status, body) = ask(path, Some(&token));
        assert_eq!(status, 200);
        assert!(body.contains("\"Bob\"") && body.contains("1000101"), "{body}");
        assert!(ask("/friend/get_friend_list", Some(&token)).1.contains("friend_info_list"));
        assert_eq!(events(&a, &friends, Some(&token)), (200, r#"{"events":[]}"#.to_string()));
        assert_eq!(events(&a, &friends, None).0, 401);
        a.set_disabled(&p.id, true).unwrap();
        assert_eq!(ask(path, Some(&token)).0, 401);
        assert_eq!(ask(path, Some("made-up")).0, 401);
    }
}
