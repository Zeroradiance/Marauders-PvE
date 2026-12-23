//! The lobby social feed writer: serializes the friend graph into
//! `bridge/social.txt`, the plain-text file the PvEDirector mod
//! (`pvesocial.lua`) reads to draw the left social bar. The mod contract is
//! `friend=NAME|STATUS|DETAIL`, `you=NAME|STATUS|AVATAR_URL`, `mail=SUBJECT`
//! and `news=LINE` lines; `#` comments are skipped and unknown keys ignored.
//!
//! Path: `MARAUDERS_SOCIAL_FEED` when set, else `<repo>/bridge/social.txt`
//! derived from the executable (`<repo>/target/release/nakama-server`), else
//! the working directory. The file is rewritten only when its content changes
//! and atomically (tmp + rename), so the mod never sees a half-written feed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use nakama_core::friend::EDGE_STATE_FRIEND;

use crate::Server;

/// How often the feed is refreshed.
const TICK: Duration = Duration::from_secs(5);

pub fn spawn(server: Arc<Server>) {
    let (tx, rx) = mpsc::channel::<()>();
    server.shutdown.on_shutdown(Arc::new(move || {
        let _ = tx.send(());
    }));
    std::thread::Builder::new()
        .name("social-feed".into())
        .spawn(move || run(server, rx))
        .expect("spawn social-feed thread");
}

fn run(server: Arc<Server>, stop: mpsc::Receiver<()>) {
    let path = feed_path();
    server.log.info(&format!("social feed: writing {}", path.display()));
    let mut last: Option<String> = None;
    loop {
        let body = build(&server);
        if last.as_deref() != Some(body.as_str()) {
            if let Err(e) = write(&path, &body) {
                server.log.error(&format!("social feed: {} ({e})", path.display()));
            }
            last = Some(body);
        }
        // The sender lives in the shutdown registry for the process lifetime,
        // so Ok (a fired signal) is the only thing that ends the loop; Err is
        // the timeout tick.
        if stop.recv_timeout(TICK).is_ok() {
            break;
        }
    }
}

/// The feed follows the local player: the online account with the most
/// friends, else the account with the most friends, else the lexicographically
/// largest user id — sorted ascending, last wins, so the pick is deterministic.
pub(crate) fn build(server: &Server) -> String {
    let online: HashSet<String> = server.auth.online_user_ids().into_iter().collect();
    let mut cands: Vec<(bool, usize, String, String)> = server
        .auth
        .list_users()
        .iter()
        .map(|acc| {
            let n = server
                .friends
                .list(&acc.user_id, 1000, Some(EDGE_STATE_FRIEND), "")
                .map(|p| p.edges.len())
                .unwrap_or(0);
            (online.contains(&acc.user_id), n, acc.user_id.clone(), acc.username.clone())
        })
        .collect();
    cands.sort();
    let mut out = String::new();
    out.push_str("# marauders-pve lobby social feed — nakama-server writes this file; pvesocial.lua reads it.\n");
    let Some((_, _, user_id, _)) = cands.last() else {
        out.push_str("# no accounts yet — the feed appears once the game has authenticated\n");
        return out;
    };
    let name_of = |id: &str| -> String {
        server.auth.get_user(id).map(|a| a.username).unwrap_or_else(|_| id.to_string())
    };
    let acc = server.auth.get_user(user_id).ok();
    let me_name = acc
        .as_ref()
        .map(|a| a.username.clone())
        .unwrap_or_else(|| user_id.to_string());
    let status = if online.contains(user_id) { "ONLINE" } else { "OFFLINE" };
    let avatar = acc
        .as_ref()
        .and_then(|a| a.avatar_url.clone())
        .unwrap_or_default();
    out.push_str(&format!("you={}|{}|{}\n", me_name, status, avatar));
    if let Ok(page) = server.friends.list(user_id, 1000, Some(EDGE_STATE_FRIEND), "") {
        for e in page.edges {
            let other = if e.source == *user_id { &e.destination } else { &e.source };
            let status = if online.contains(other) { "ONLINE" } else { "OFFLINE" };
            out.push_str(&format!("friend={}|{}|\n", name_of(other), status));
        }
    }
    // Recent mail: the followed player's newest notifications, so the rail can
    // show the backend's mail surface (lane 5: mail = backend mail). Newest
    // first; pipes inside a subject would break the line contract, so they
    // become slashes.
    if let Ok(page) = server.notifications.list(user_id, 10, "") {
        for n in page.notifications.iter().rev() {
            out.push_str(&format!("mail={}\n", n.subject.replace('|', "/")));
        }
    }
    // Announcements ("paper", lane 5): the operator's `announcement` console
    // setting, one `news=` line per non-empty line. The host writes it through
    // the console (dashboard or the api key); the mod ignores unknown keys, so
    // an older panel simply skips the section.
    if let Some(news) = server.console.setting("announcement") {
        for line in news.lines() {
            let line = line.trim();
            if !line.is_empty() {
                out.push_str(&format!("news={}\n", line.replace('|', "/")));
            }
        }
    }
    out
}

fn feed_path() -> PathBuf {
    if let Ok(p) = std::env::var("MARAUDERS_SOCIAL_FEED") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    // The exe lives at <repo>/target/<profile>/nakama-server; the repo root is
    // three parents up.
    if let Ok(exe) = std::env::current_exe() {
        let mut up = exe.as_path();
        for _ in 0..3 {
            if let Some(p) = up.parent() {
                up = p;
            }
        }
        return up.join("bridge").join("social.txt");
    }
    std::env::current_dir().unwrap_or_default().join("bridge").join("social.txt")
}

/// tmp + rename so a reader never observes a partial feed.
fn write(path: &Path, body: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, body)?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_path_prefers_env_then_exe_then_cwd() {
        std::env::set_var("MARAUDERS_SOCIAL_FEED", "/tmp/x/social.txt");
        assert_eq!(feed_path(), PathBuf::from("/tmp/x/social.txt"));
        std::env::remove_var("MARAUDERS_SOCIAL_FEED");
        let p = feed_path();
        assert!(p.ends_with("bridge/social.txt"));
    }

    #[test]
    fn write_is_atomic_and_complete() {
        let dir = std::env::temp_dir().join("pve-social-feed-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("social.txt");
        write(&path, "friend=ASH|ONLINE|\n").unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert_eq!(body, "friend=ASH|ONLINE|\n");
        assert!(!dir.join("social.txt.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}