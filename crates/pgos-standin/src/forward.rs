//! With `--server`, ask the server who the player is: the request's path goes to it with the launcher's sign-in
//! token. Signed out, refused or unreachable, the canned reply answers, so the game still starts. The token is
//! added to the outgoing request only, never to the wire log, and the game's own request body is not sent on.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

static SERVER: OnceLock<(String, PathBuf)> = OnceLock::new();
const WAIT: Duration = Duration::from_secs(2);

/// `server` is http://host:port. The token file is read for every request, so signing in needs no restart.
pub fn configure(server: String, token_file: PathBuf) {
    let _ = SERVER.set((server, token_file));
}

/// A made-up friend to try the game's friends panel with (`--test-friend NAME`).
static FRIEND: OnceLock<String> = OnceLock::new();

pub fn test_friend(name: String) {
    let _ = FRIEND.set(name);
}

/// The friends list with one friend. The shape is what `pgos_client.dll` parses (`FUN_1803e5170`): who they are, whether
/// they are on, and what they are to you. A missing part is read as empty, and the panel then shows nobody.
fn friend_list(name: &str) -> String {
    serde_json::json!({"result": 0, "msg": "success", "body": {"friend_info_list": [{
        "player_info": {"player_id": "2000001", "display_name": name, "account_platform": "5", "account_provider": 5},
        "player_presence": {"status": 1, "presence": ""},
        "relationship_info": {"is_friend": true, "is_blocked": false, "friend_remark": "", "befriend_time": 1767225600},
        "last_play_time": 0
    }]}})
    .to_string()
}

/// "Is this player on?" (rsp parser `FUN_18036b760`: the presence is the body itself; `EClientOnlineStatus` 1 is Online).
/// The panel shows this over what the friends list said.
const ONLINE: &str = r#"{"result":0,"msg":"success","body":{"status":1,"presence":""}}"#;

/// The reply body for `path`.
pub fn body_for(path: &str) -> String {
    if let Some(name) = FRIEND.get().filter(|_| path == "/friend/get_friend_list") {
        return friend_list(name);
    }
    if FRIEND.get().is_some() && path == "/player/get_presence" {
        return ONLINE.to_string();
    }
    SERVER
        .get()
        .filter(|_| forwards(path))
        .and_then(|(server, file)| {
            let token = std::fs::read_to_string(file).ok()?;
            fetch(server, token.trim(), path)
        })
        .unwrap_or_else(|| nakama_protocol::pgos::body_for(path))
}

/// Telemetry and the message service stay local: they say nothing about who you are.
pub fn forwards(path: &str) -> bool {
    nakama_protocol::pgos::is_pgos_path(path)
        && !["/dr/", "/msgsvr/", "/online/"].iter().any(|p| path.starts_with(p))
}

/// The server's 200 body, or None.
pub fn fetch(server: &str, token: &str, path: &str) -> Option<String> {
    let host = server.strip_prefix("http://")?.trim_end_matches('/');
    let clean = |s: &str| !s.is_empty() && !s.contains(['\r', '\n', ' ']);
    if !clean(token) || !clean(path) {
        return None;
    }
    let addr = host.to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, WAIT).ok()?;
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.set_write_timeout(Some(WAIT)).ok()?;
    // one write: `write!` straight to the socket would send it in pieces
    let request = format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nx-pve-token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut reply = Vec::new();
    stream.take(1 << 20).read_to_end(&mut reply).ok()?;
    let reply = String::from_utf8(reply).ok()?;
    let (head, body) = reply.split_once("\r\n\r\n")?;
    head.starts_with("HTTP/1.1 200").then(|| body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn one_shot(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let got = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            s.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        (url, got)
    }

    #[test]
    fn a_good_answer_comes_back_and_the_token_goes_in_a_header() {
        let (url, got) = one_shot("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(fetch(&url, "abc123", "/player/get_player_detail").as_deref(), Some("{}"));
        let request = got.join().unwrap();
        assert!(request.starts_with("POST /player/get_player_detail HTTP/1.1\r\n"), "{request}");
        assert!(request.contains("x-pve-token: abc123\r\n"));
    }

    #[test]
    fn refused_or_unreachable_is_none() {
        let (url, got) = one_shot("HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(fetch(&url, "abc123", "/friend/get_friend_list"), None);
        got.join().unwrap();
        assert_eq!(fetch("http://127.0.0.1:1", "abc123", "/friend/get_friend_list"), None);
        assert_eq!(fetch(&url, "two words", "/friend/get_friend_list"), None);
    }

    #[test]
    fn a_test_friend_is_listed_only_in_the_friends_list() {
        let body = friend_list("Hob");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        let one = &v["body"]["friend_info_list"][0];
        let player = &one["player_info"];
        assert_eq!((v["result"].as_u64(), player["display_name"].as_str()), (Some(0), Some("Hob")));
        // ids are strings on this wire
        assert!(player["player_id"].is_string(), "{body}");
        assert_eq!(one["relationship_info"]["is_friend"], true);
        assert!(one["player_presence"]["status"].is_u64(), "{body}");
    }

    #[test]
    fn the_online_answer_is_the_presence_itself() {
        let v: serde_json::Value = serde_json::from_str(ONLINE).unwrap();
        assert_eq!(v["body"]["status"], 1);
    }

    #[test]
    fn only_requests_about_the_player_leave_the_pc() {
        assert!(forwards("/friend/get_friend_list") && forwards("/auth/authentication"));
        assert!(!forwards("/dr/metrics") && !forwards("/msgsvr/get_im_offline_personal_msg") && !forwards("/wsproxy"));
    }
}
