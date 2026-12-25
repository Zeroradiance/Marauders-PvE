//! `/pve/account/*`: sign up, sign in, change password, sign out (the launcher's calls). Bodies and tokens are
//! never logged.

use std::net::TcpStream;

use crate::accounts::{AccountError, Accounts};
use crate::http::{Request, header, respond};
use crate::Server;

pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    if !req.path.starts_with("/pve/account/") {
        return false;
    }
    let token = header(&req.headers, "x-pve-token");
    let (status, body) = route(&server.accounts, &req.method, &req.path, token, &req.body);
    respond(stream, status, &body);
    true
}

fn status_of(e: AccountError) -> u16 {
    match e {
        AccountError::BadUsername | AccountError::WeakPassword => 400,
        AccountError::WrongLogin | AccountError::BadToken => 401,
        AccountError::Disabled | AccountError::MustChange => 403,
        AccountError::NotFound => 404,
        AccountError::Taken => 409,
        AccountError::Locked | AccountError::Busy => 429,
        AccountError::Unavailable => 503,
    }
}

pub fn route(accounts: &Accounts, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String) {
    let body: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let field = |name: &str| body.get(name).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let token = token.unwrap_or("");
    let signed_in = |r: Result<(crate::accounts::Player, String), AccountError>| {
        r.map(|(p, token)| {
            serde_json::json!({"token": token, "username": p.username, "number": p.number, "must_change": p.must_change})
        })
    };
    let result = match (method, path) {
        // who the token belongs to: the launcher checks it before the game starts
        ("GET", "/pve/account/me") => accounts
            .player_for(token)
            .map(|p| serde_json::json!({"username": p.username, "number": p.number, "must_change": false})),
        ("POST", "/pve/account/register") => signed_in(accounts.register(&field("username"), &field("password"))),
        ("POST", "/pve/account/login") => signed_in(accounts.login(&field("username"), &field("password"))),
        ("POST", "/pve/account/password") => accounts
            .change_password(token, &field("old"), &field("new"))
            .map(|_| serde_json::json!({})),
        ("POST", "/pve/account/logout") => {
            accounts.logout(token);
            Ok(serde_json::json!({}))
        }
        _ => return (404, r#"{"error":"not found"}"#.to_string()),
    };
    match result {
        Ok(v) => (200, v.to_string()),
        Err(e) => (status_of(e), serde_json::json!({"error": e.to_string()}).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nakama_storage::StorageService;
    use std::sync::Arc;

    fn post(a: &Accounts, path: &str, token: Option<&str>, body: &str) -> (u16, serde_json::Value) {
        let (status, body) = route(a, "POST", path, token, body.as_bytes());
        (status, serde_json::from_str(&body).unwrap())
    }

    #[test]
    fn sign_up_sign_in_and_change_password() {
        let a = Accounts::new(Arc::new(StorageService::new()));
        let body = r#"{"username":"Bob","password":"password1"}"#;
        let (status, v) = post(&a, "/pve/account/register", None, body);
        assert_eq!((status, v["number"].as_u64()), (200, Some(1000101)));
        assert_eq!(v["must_change"], false);
        assert_eq!(post(&a, "/pve/account/register", None, body).0, 409);
        let wrong = post(&a, "/pve/account/login", None, r#"{"username":"Bob","password":"password9"}"#);
        let unknown = post(&a, "/pve/account/login", None, r#"{"username":"Zed","password":"password9"}"#);
        assert_eq!(wrong, unknown);
        assert_eq!(wrong.0, 401);
        let token = v["token"].as_str().unwrap();
        let change = r#"{"old":"password1","new":"password2"}"#;
        assert_eq!(post(&a, "/pve/account/password", Some(token), change).0, 200);
        assert_eq!(route(&a, "GET", "/pve/account/me", Some(token), b"").0, 200);
        assert_eq!(route(&a, "GET", "/pve/account/me", Some("made-up"), b"").0, 401);
        assert_eq!(post(&a, "/pve/account/password", None, change).0, 401);
        assert_eq!(post(&a, "/pve/account/logout", Some(token), "{}").0, 200);
        assert_eq!(post(&a, "/pve/account/password", Some(token), change).0, 401);
    }
}
