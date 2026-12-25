//! Your account on a Marauders PvE server: sign up and in, change the password, sign out. The server address is
//! in config/server_url.txt, the sign-in token in config/account_token (the stand-in reads it), and the name and
//! player number last heard in config/account.json. The password is never written anywhere.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const TOKEN_FILE: &str = "config/account_token";
const URL_FILE: &str = "config/server_url.txt";
const INFO_FILE: &str = "config/account.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Signed {
    pub username: String,
    pub number: u64,
    pub must_change: bool,
}

pub fn server_url(root: &Path) -> Option<String> {
    let url = std::fs::read_to_string(root.join(URL_FILE)).ok()?;
    let url = url.trim();
    (!url.is_empty()).then(|| url.to_string())
}

/// The folder holding a copy's sign-in: the project for the first, backend/joiners/<n> for the second copy, which
/// is another player on the same server (scripts/pvemode.py reads its token there).
pub fn player_root(root: &Path, player: u64) -> Result<std::path::PathBuf, String> {
    if player < 2 {
        return Ok(root.to_path_buf());
    }
    let own = root.join(format!("backend/joiners/{}", player.min(9)));
    set_server_url(&own, &server_url(root).unwrap_or_default())?;
    Ok(own)
}

/// Saves the server's address. A changed address signs out: a token is only good on the server that gave it.
pub fn set_server_url(root: &Path, url: &str) -> Result<(), String> {
    let url = url.trim().trim_end_matches('/');
    let url = match url {
        "" => String::new(),
        u if u.starts_with("http://") => u.to_string(),
        u if u.contains("://") => return Err("The address has to start with http:// for now.".into()),
        u => format!("http://{u}"),
    };
    if server_url(root).unwrap_or_default() != url {
        forget(root);
    }
    write(root, URL_FILE, &url)
}

fn write(root: &Path, rel: &str, text: &str) -> Result<(), String> {
    let path = root.join(rel);
    let fail = |e: std::io::Error| format!("can't write {}: {e}", path.display());
    std::fs::create_dir_all(path.parent().expect("a file under the root")).map_err(fail)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(&path).map_err(fail)?, text.as_bytes()).map_err(fail)
}

fn token(root: &Path) -> Option<String> {
    let t = std::fs::read_to_string(root.join(TOKEN_FILE)).ok()?;
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn forget(root: &Path) {
    let _ = std::fs::remove_file(root.join(TOKEN_FILE));
    let _ = std::fs::remove_file(root.join(INFO_FILE));
}

/// The account this PC is signed in to, as last heard.
pub fn status(root: &Path) -> Option<Signed> {
    token(root)?;
    serde_json::from_str(&std::fs::read_to_string(root.join(INFO_FILE)).ok()?).ok()
}

/// (status, the server's JSON), or an error sentence when it can't be reached.
fn call(root: &Path, method: &str, path: &str, body: Option<serde_json::Value>) -> Result<(u16, serde_json::Value), String> {
    let url = server_url(root).ok_or("Enter the server's address first.")?;
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).redirects(0).build();
    let mut request = agent.request(method, &format!("{url}{path}"));
    if let Some(t) = token(root) {
        request = request.set("x-pve-token", &t);
    }
    let response = match body {
        Some(v) => request.set("content-type", "application/json").send_string(&v.to_string()),
        None => request.call(),
    };
    let response = match response {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(_) => return Err(format!("Can't reach the server at {url}.")),
    };
    let status = response.status();
    let json = response.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    Ok((status, json))
}

fn refusal(status: u16, v: &serde_json::Value) -> String {
    v["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("The server answered {status}."))
}

fn keep(root: &Path, signed: &Signed) -> Result<(), String> {
    write(root, INFO_FILE, &serde_json::to_string(signed).map_err(|e| e.to_string())?)
}

fn enter(root: &Path, path: &str, username: &str, password: &str) -> Result<Signed, String> {
    let body = serde_json::json!({"username": username, "password": password});
    let (status, v) = call(root, "POST", path, Some(body))?;
    let (200, Some(token)) = (status, v["token"].as_str()) else { return Err(refusal(status, &v)) };
    let signed: Signed = serde_json::from_value(v.clone()).map_err(|e| format!("The server's answer: {e}"))?;
    write(root, TOKEN_FILE, token)?;
    keep(root, &signed)?;
    Ok(signed)
}

pub fn sign_up(root: &Path, username: &str, password: &str) -> Result<Signed, String> {
    enter(root, "/pve/account/register", username, password)
}

pub fn sign_in(root: &Path, username: &str, password: &str) -> Result<Signed, String> {
    enter(root, "/pve/account/login", username, password)
}

pub fn change_password(root: &Path, old: &str, new: &str) -> Result<(), String> {
    let (code, v) = call(root, "POST", "/pve/account/password", Some(serde_json::json!({"old": old, "new": new})))?;
    if code != 200 {
        return Err(refusal(code, &v));
    }
    match status(root) {
        Some(mut s) => {
            s.must_change = false;
            keep(root, &s)
        }
        None => Ok(()),
    }
}

/// Signs this PC out, telling the server if it can be reached.
pub fn sign_out(root: &Path) {
    let _ = call(root, "POST", "/pve/account/logout", Some(serde_json::json!({})));
    forget(root);
}

/// Ask the server whether this PC is still signed in: a new name is kept, a reset asks for a new password, and a
/// token it no longer takes is dropped. Unreachable: the last answer stands, with the reason.
pub fn refresh(root: &Path) -> (Option<Signed>, Option<String>) {
    if token(root).is_none() {
        return (None, None);
    }
    match call(root, "GET", "/pve/account/me", None) {
        Ok((200, v)) => {
            if let Ok(signed) = serde_json::from_value::<Signed>(v) {
                let _ = keep(root, &signed);
            }
            (status(root), None)
        }
        Ok((401, v)) => {
            forget(root);
            (None, Some(refusal(401, &v)))
        }
        Ok((status_code, v)) => {
            let why = refusal(status_code, &v);
            if let Some(mut s) = status(root).filter(|_| why.contains("reset")) {
                s.must_change = true;
                let _ = keep(root, &s);
            }
            (status(root), Some(why))
        }
        Err(e) => (status(root), Some(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;

    fn root(name: &str, url: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pve-account-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        set_server_url(&dir, url).unwrap();
        dir
    }

    /// A server that answers one request with `status` and `body`.
    fn one_shot(status: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            // the headers and the JSON body, which may arrive apart
            while !got.windows(4).any(|w| w == b"\r\n\r\n") || (got.starts_with(b"POST") && !got.ends_with(b"}")) {
                let n = s.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
            }
            let reply = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            s.write_all(reply.as_bytes()).unwrap();
        });
        url
    }

    const BOB: &str = r#"{"token":"t0ken","username":"Bob","number":1000101,"must_change":false}"#;

    #[test]
    fn signing_in_keeps_the_token_and_not_the_password() {
        let dir = root("in", &one_shot("200 OK", BOB));
        let signed = sign_in(&dir, "Bob", "very-secret-pw").unwrap();
        assert_eq!((signed.username.as_str(), signed.number), ("Bob", 1000101));
        assert_eq!(status(&dir), Some(signed));
        assert_eq!(std::fs::read_to_string(dir.join(TOKEN_FILE)).unwrap(), "t0ken");
        for file in [TOKEN_FILE, INFO_FILE, URL_FILE] {
            assert!(!std::fs::read_to_string(dir.join(file)).unwrap().contains("very-secret-pw"), "{file}");
        }
    }

    #[test]
    fn a_refused_sign_in_leaves_nothing_and_says_why() {
        let dir = root("refused", &one_shot("401 Unauthorized", r#"{"error":"Wrong name or password."}"#));
        assert_eq!(sign_in(&dir, "Bob", "nope-nope").unwrap_err(), "Wrong name or password.");
        assert!(!dir.join(TOKEN_FILE).exists());
    }

    #[test]
    fn signing_out_works_with_the_server_down_and_a_new_address_signs_out() {
        let dir = root("out", &one_shot("200 OK", BOB));
        sign_in(&dir, "Bob", "password1").unwrap();
        sign_out(&dir); // the one-shot server is gone
        assert!(status(&dir).is_none() && !dir.join(TOKEN_FILE).exists());
        set_server_url(&dir, &one_shot("200 OK", BOB)).unwrap();
        sign_in(&dir, "Bob", "password1").unwrap();
        set_server_url(&dir, "somewhere.example:7350").unwrap();
        assert!(status(&dir).is_none());
        assert_eq!(server_url(&dir).as_deref(), Some("http://somewhere.example:7350"));
        assert!(set_server_url(&dir, "https://somewhere.example").is_err());
    }

    #[test]
    fn a_reset_is_noticed() {
        let dir = root("reset", &one_shot("200 OK", BOB));
        sign_in(&dir, "Bob", "password1").unwrap();
        let url = one_shot("403 Forbidden", r#"{"error":"Your password was reset. Pick a new one."}"#);
        write(&dir, URL_FILE, &url).unwrap();
        let (signed, why) = refresh(&dir);
        assert!(signed.unwrap().must_change);
        assert!(why.unwrap().contains("reset"));
    }

    #[test]
    fn the_second_copy_signs_in_on_its_own_on_the_same_server() {
        let url = one_shot("200 OK", r#"{"token":"two","username":"Bea","number":1000102,"must_change":false}"#);
        let dir = root("second", &url);
        write(&dir, TOKEN_FILE, "one").unwrap();
        let own = player_root(&dir, 2).unwrap();
        assert_eq!(server_url(&own), Some(url));
        sign_in(&own, "Bea", "password1").unwrap();
        assert_eq!(std::fs::read_to_string(own.join(TOKEN_FILE)).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(dir.join(TOKEN_FILE)).unwrap(), "one");
        assert_eq!(player_root(&dir, 1).unwrap(), dir);
        // the same address again keeps the second copy signed in
        assert!(status(&player_root(&dir, 2).unwrap()).is_some());
    }
}
