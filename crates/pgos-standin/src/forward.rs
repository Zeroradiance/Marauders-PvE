//! With `--server`, ask the server who the player is: the request's path goes to it with the launcher's sign-in
//! token. Signed out, refused or unreachable, the canned reply answers, so the game still starts. The token is
//! added to the outgoing request only, never to the wire log. The game's own request body is sent on only where
//! it names another player (`needs_body`).

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static SERVER: OnceLock<(String, PathBuf)> = OnceLock::new();
const WAIT: Duration = Duration::from_secs(2);

/// `server` is http://host:port. The token file is read for every request, so signing in needs no restart.
pub fn configure(server: String, token_file: PathBuf) {
    let _ = SERVER.set((server, token_file));
}

/// Your crew and the recruits looking for work are your bot friends: the mod writes them to `bot_friends.tsv` in the
/// bridge folder (`id<TAB>name`), and inviting one to your crew goes back to it as `invite <id>` in `crew_cmd`.
const BRIDGE: &str = "bridge";
/// A bot friend's player id is the mod's recruit id on top of this, clear of real accounts.
const BOT: u64 = 3_000_000;

fn bots(list: &str) -> Vec<(u64, &str)> {
    list.lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            Some((id.trim().parse().ok()?, name.trim()))
        })
        .collect()
}

fn bot_list() -> String {
    std::fs::read_to_string(Path::new(BRIDGE).join("bot_friends.tsv")).unwrap_or_default()
}

/// `base` (the friends list from the server, or the empty one) with the bots added. The shape is what `pgos_client.dll`
/// parses (`FUN_1803e5170`): a missing part is read as empty, and the panel then shows nobody.
fn with_bots(base: &str, bots: &[(u64, &str)]) -> String {
    let Ok(mut reply) = serde_json::from_str::<serde_json::Value>(base) else { return base.to_string() };
    let Some(list) = reply["body"]["friend_info_list"].as_array_mut() else { return base.to_string() };
    list.extend(bots.iter().map(|(id, name)| {
        json!({
            "player_info": {
                "player_id": (BOT + id).to_string(), "display_name": name, "account_platform": "5", "account_provider": 5,
                "avatar_uri": crate::avatar::uri_for(&(BOT + id).to_string())
            },
            "player_presence": {"status": 1, "presence": ""},
            "relationship_info": {"is_friend": true, "is_blocked": false, "friend_remark": "", "befriend_time": 1767225600},
            "last_play_time": 0
        })
    }));
    reply.to_string()
}

/// The server's answer on who is on (`data` by player id, parser `FUN_1803e4f10`) with the bots asked about, who
/// always are.
fn with_bot_presence(base: &str, request_body: &str) -> String {
    let request: Value = serde_json::from_str(request_body).unwrap_or_default();
    let mut reply: Value = serde_json::from_str(base).unwrap_or_default();
    if !reply["body"]["data"].is_object() {
        reply = json!({"result": 0, "msg": "success", "body": {"data": {}, "fail_players": []}});
    }
    let ids = request["player_ids"].as_array();
    for id in ids.into_iter().flatten().filter_map(Value::as_str) {
        if id.parse::<u64>().is_ok_and(|n| n >= BOT) {
            reply["body"]["data"][id] = json!({"status": 1, "presence": ""});
        }
    }
    reply.to_string()
}

/// The recruit ids among the players a `/party/invite` request asks for.
fn invited(request_body: &str) -> Vec<u64> {
    let Ok(request) = serde_json::from_str::<serde_json::Value>(request_body) else { return Vec::new() };
    let ids = request["invitee_player_ids"].as_array();
    ids.into_iter().flatten().filter_map(|id| id.as_str()?.parse::<u64>().ok()?.checked_sub(BOT)).collect()
}

/// "Is this player on?" (rsp parser `FUN_18036b760`: the presence is the body itself; `EClientOnlineStatus` 1 is Online).
/// The panel shows this over what the friends list said.
const ONLINE: &str = r#"{"result":0,"msg":"success","body":{"status":1,"presence":""}}"#;

/// Who a player is (`PlayerInfo`, parser `FUN_180072920`; ids and platform are strings).
fn player_info(request_body: &str, bots: &[(u64, &str)]) -> String {
    let request: Value = serde_json::from_str(request_body).unwrap_or_default();
    let asked = request["player_id"].as_str().map_or_else(you_id, str::to_string);
    let bot = asked.parse::<u64>().ok().and_then(|id| id.checked_sub(BOT));
    let name = bot.and_then(|id| bots.iter().find(|b| b.0 == id)).map_or_else(
        || {
            let detail: Value = serde_json::from_str(&body_for("/player/get_player_detail")).unwrap_or_default();
            detail["body"]["display_name"].as_str().unwrap_or_default().to_string()
        },
        |b| b.1.to_string(),
    );
    let avatar = crate::avatar::uri_for(&asked);
    json!({"result": 0, "msg": "success", "body": {
        "player_id": asked, "avatar_uri": avatar, "display_name": name, "account_provider": 5, "account_platform": "5", "custom_info": {}
    }})
    .to_string()
}

/// What the game last told the crew: `global` is its mode, region and ship, `player` your ready state and look.
struct CrewData {
    version: u64,
    global: String,
    player: String,
}
static CREW_DATA: Mutex<CrewData> = Mutex::new(CrewData { version: 0, global: String::new(), player: String::new() });

/// Your own player id, as the sign-in answered it.
fn you() -> Value {
    let auth: Value = serde_json::from_str(&body_for("/auth/authentication")).unwrap_or_default();
    auth["body"]["player_id"].clone()
}

pub fn you_id() -> String {
    let id = you();
    id.as_str().map_or_else(|| id.to_string(), str::to_string)
}

/// The reply to setting either half of the crew data. The SDK replaces all it knows with this body
/// (`FUN_180155570`, `FUN_18016b410`), and the lobby draws the crew's mode, region and ship from it: with nothing
/// here the region goes blank and the ship picture spins for ever.
fn set_crew_data(request_body: &str) -> String {
    let request: Value = serde_json::from_str(request_body).unwrap_or_default();
    let id = you_id();
    let mut data = CREW_DATA.lock().unwrap_or_else(|e| e.into_inner());
    data.version += 1;
    if let Some(global) = request["global_custom_data"].as_str() {
        data.global = global.to_string();
    }
    if let Some(player) = request["player_custom_data"].as_str() {
        data.player = player.to_string();
    }
    json!({"result": 0, "msg": "success", "body": {
        "version": data.version, "global_custom_data": data.global, "player_custom_data": {id: data.player}
    }})
    .to_string()
}

/// The crew the game asks for before its first invite (rsp parser `FUN_18016b7b0`), with you alone in it. `leader` and
/// each of `members` are player objects (`FUN_180072920`): the lobby compares `leader.player_id` with your own to pick
/// the captain's view (START MATCHMAKING, empty slots) over a member's (READY, LEAVE CREW). Who else shows in the
/// slots is the mod's business: it draws your hired crew.
fn crew() -> String {
    let you = json!({"player_id": you(), "account_platform": "5", "account_provider": 5});
    json!({"result": 0, "msg": "success", "body": {"party_info": {
        "party_id": "crew-1", "leader": you, "max_player": 5, "members": [you], "created_time": 0, "chat_channel_id": ""
    }}})
    .to_string()
}

/// Any other crew request: a "not found" there shows "Crew error" and takes the side bar.
const DONE: &str = r#"{"result":0,"msg":"success","body":{}}"#;
/// For leave, dismiss, invite, kick and transfer the SDK reads the body as `nullptr_t`: anything but null, even
/// `{}`, throws "type must be null" and the game gets error 200009 (LEAVE CREW then does nothing).
const EMPTY: &str = r#"{"result":0,"msg":"success","body":null}"#;

/// The reply to `path`, given the request's body.
pub fn answer(path: &str, request_body: &str) -> String {
    match path {
        "/party/create" => {
            let mut data = CREW_DATA.lock().unwrap_or_else(|e| e.into_inner());
            (data.global, data.player) = Default::default();
            drop(data);
            crew()
        }
        "/party/set_global_custom_data" | "/party/set_player_custom_data" => set_crew_data(request_body),
        "/party/invite" => {
            let orders: String = invited(request_body).iter().map(|id| format!("invite {id}\n")).collect();
            let file = Path::new(BRIDGE).join("crew_cmd");
            let written = std::fs::OpenOptions::new().create(true).append(true).open(&file);
            if let Err(e) = written.and_then(|mut f| f.write_all(orders.as_bytes())) {
                eprintln!("pgos-standin: cannot write {}: {e}", file.display());
            }
            EMPTY.to_string()
        }
        "/party/leave" | "/party/dismiss" | "/party/kick" | "/party/transfer_leader" => EMPTY.to_string(),
        _ if path.starts_with("/party/") => DONE.to_string(),
        "/player/get_presence" if request_body.contains("\"3000") => ONLINE.to_string(),
        "/player/get_player_presence" => with_bot_presence(&asked(path, request_body), request_body),
        "/friend/get_friend_list" => with_bots(&body_for(path), &bots(&bot_list())),
        "/player/get_player_info" => other_player(path, request_body)
            .unwrap_or_else(|| player_info(request_body, &bots(&bot_list()))),
        _ => with_pictures(&asked(path, request_body)),
    }
}

/// The server's word on another account. None for yourself, a bot, or when the server has nothing to say.
fn other_player(path: &str, request_body: &str) -> Option<String> {
    let request: Value = serde_json::from_str(request_body).ok()?;
    let id: u64 = request["player_id"].as_str()?.parse().ok()?;
    if id >= BOT || id.to_string() == you_id() {
        return None;
    }
    let reply = from_server(path, request_body)?;
    let found: Value = serde_json::from_str(&reply).ok()?;
    (found["body"]["player_id"] == request["player_id"]).then(|| with_pictures(&reply))
}

/// The server keeps no pictures: give every player in its reply the one this PC serves.
fn with_pictures(reply: &str) -> String {
    fn fill(v: &mut Value) {
        match v {
            Value::Object(map) => {
                if map.get("avatar_uri").is_some_and(|a| a == "") {
                    if let Some(id) = map.get("player_id").and_then(Value::as_str) {
                        let uri = crate::avatar::uri_for(id);
                        map.insert("avatar_uri".into(), uri.into());
                    }
                }
                map.values_mut().for_each(fill);
            }
            Value::Array(all) => all.iter_mut().for_each(fill),
            _ => {}
        }
    }
    match serde_json::from_str::<Value>(reply) {
        Ok(mut v) => {
            fill(&mut v);
            v.to_string()
        }
        Err(_) => reply.to_string(),
    }
}

/// The requests the server cannot answer without knowing whom they are about.
fn needs_body(path: &str) -> bool {
    path.starts_with("/friend/") || matches!(path, "/player/search_player" | "/player/get_presence" | "/player/get_player_presence" | "/player/get_player_info" | "/player/add_to_blocklist" | "/player/remove_from_blocklist")
}

fn from_server(path: &str, request_body: &str) -> Option<String> {
    let (server, file) = SERVER.get().filter(|_| forwards(path))?;
    let token = std::fs::read_to_string(file).ok()?;
    fetch(server, token.trim(), path, if needs_body(path) { request_body } else { "" })
}

/// The reply body for `path`, from the server if it knows better than the canned one.
fn asked(path: &str, request_body: &str) -> String {
    from_server(path, request_body).unwrap_or_else(|| nakama_protocol::pgos::body_for(path))
}

/// The live updates the server has for you, as messages for the game's socket. The header lines are what
/// `pgos_client.dll` routes on (`Service`, then `MsgType`: `FUN_180438b20`).
pub fn events() -> Vec<String> {
    from_server("/pve/events", "").map(|reply| messages(&reply)).unwrap_or_default()
}

fn messages(reply: &str) -> Vec<String> {
    let reply: Value = serde_json::from_str(&with_pictures(reply)).unwrap_or_default();
    let all = reply["events"].as_array();
    all.into_iter()
        .flatten()
        .filter_map(|e| {
            let line = |s: &str| (!s.is_empty() && !s.contains(['\r', '\n'])).then(|| s.to_string());
            let (kind, service) = (line(e["type"].as_str()?)?, line(e["service"].as_str()?)?);
            Some(format!("MsgType:{kind}\nService:{service}\n\n{}", e["body"]))
        })
        .collect()
}

/// `asked` for the requests that say nothing the server needs.
pub fn body_for(path: &str) -> String {
    asked(path, "")
}

/// Telemetry and the message service stay local: they say nothing about who you are.
pub fn forwards(path: &str) -> bool {
    path == "/pve/events"
        || nakama_protocol::pgos::is_pgos_path(path)
        && !["/dr/", "/msgsvr/", "/online/"].iter().any(|p| path.starts_with(p))
}

/// The server's 200 body, or None.
pub fn fetch(server: &str, token: &str, path: &str, body: &str) -> Option<String> {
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
    let request = format!("POST {path} HTTP/1.1\r\nHost: {host}\r\nx-pve-token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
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

    /// The crew tests share the one `CREW_DATA`.
    static CREW_TESTS: Mutex<()> = Mutex::new(());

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
        assert_eq!(fetch(&url, "abc123", "/player/get_player_detail", "").as_deref(), Some("{}"));
        let request = got.join().unwrap();
        assert!(request.starts_with("POST /player/get_player_detail HTTP/1.1\r\n"), "{request}");
        assert!(request.contains("x-pve-token: abc123\r\n"));
    }

    #[test]
    fn refused_or_unreachable_is_none() {
        let (url, got) = one_shot("HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(fetch(&url, "abc123", "/friend/get_friend_list", ""), None);
        got.join().unwrap();
        assert_eq!(fetch("http://127.0.0.1:1", "abc123", "/friend/get_friend_list", ""), None);
        assert_eq!(fetch(&url, "two words", "/friend/get_friend_list", ""), None);
    }

    #[test]
    fn the_games_words_go_to_the_server() {
        let (url, got) = one_shot("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        assert!(fetch(&url, "abc123", "/friend/add_friend_request", r#"{"player_id":"1000102"}"#).is_some());
        let request = got.join().unwrap();
        assert!(request.ends_with("\r\nContent-Length: 23\r\nConnection: close\r\n\r\n{\"player_id\":\"1000102\"}"), "{request}");
        assert!(needs_body("/player/search_player") && !needs_body("/auth/authentication") && !needs_body("/player/set_player_kvdata"));
    }

    #[test]
    fn players_get_a_picture_and_updates_become_socket_messages() {
        let reply = r#"{"events":[{"service":"friend","type":"OnFriendRequest","body":{"friend_request_info":
            {"player_info":{"player_id":"1000102","avatar_uri":""}}}},{"service":"a\nb","type":"x","body":{}}]}"#;
        let got = messages(reply);
        assert_eq!(got.len(), 1);
        let (head, body) = got[0].split_once("\n\n").unwrap();
        assert_eq!(head, "MsgType:OnFriendRequest\nService:friend");
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["friend_request_info"]["player_info"]["avatar_uri"], crate::avatar::uri_for("1000102"));
    }

    #[test]
    fn bot_friends_join_the_friends_list() {
        let list = bots("2\tHob\nnot a line\n7\tJuno\n");
        let base = r#"{"result":0,"msg":"success","body":{"friend_info_list":[{"player_info":{"player_id":"1"}}]}}"#;
        let v: serde_json::Value = serde_json::from_str(&with_bots(base, &list)).unwrap();
        let all = v["body"]["friend_info_list"].as_array().unwrap();
        assert_eq!(all.len(), 3);
        // ids are strings on this wire
        assert_eq!(all[1]["player_info"]["player_id"], "3000002");
        assert_eq!(all[1]["player_info"]["avatar_uri"], crate::avatar::uri(7352, "3000002"));
        assert_eq!(all[2]["player_info"]["display_name"], "Juno");
        assert_eq!(all[2]["relationship_info"]["is_friend"], true);
        assert_eq!(all[2]["player_presence"]["status"], 1);
        // a reply that is not a friends list is left alone
        assert_eq!(with_bots("{}", &list), "{}");
    }

    #[test]
    fn bots_are_online_beside_what_the_server_says() {
        let asked = r#"{"player_ids":["3000002","1000102"]}"#;
        let server = r#"{"result":0,"msg":"success","body":{"data":{"1000102":{"status":0,"presence":""}},"fail_players":[]}}"#;
        for base in [server, "{}"] {
            let v: Value = serde_json::from_str(&with_bot_presence(base, asked)).unwrap();
            assert_eq!(v["body"]["data"]["3000002"]["status"], 1);
        }
        let v: Value = serde_json::from_str(&with_bot_presence(server, asked)).unwrap();
        assert_eq!(v["body"]["data"]["1000102"]["status"], 0);
        assert!(needs_body("/player/get_player_presence") && needs_body("/player/get_presence"));
    }

    #[test]
    fn an_invite_names_only_bots() {
        let body = r#"{"invitee_player_ids":["3000002","1000001","x"],"party_id":"crew-1"}"#;
        assert_eq!(invited(body), [2]);
        assert!(invited("null").is_empty());
    }

    /// The profile card asks this first and, on an empty answer, asks again every 10 seconds and never fills.
    #[test]
    fn player_info_says_who_was_asked_about() {
        let you = info("1000001", &[]);
        assert_eq!(you["player_id"], "1000001");
        assert_eq!(you["display_name"], "Zeroradiance");
        assert_eq!(you["account_platform"], "5");
        // no picture URL leaves the card's loading ring turning for ever
        assert_eq!(you["avatar_uri"], crate::avatar::uri(7352, "1000001"));
        let bot = info("3000007", &[(7, "Juno")]);
        assert_eq!(bot["player_id"], "3000007");
        assert_eq!(bot["display_name"], "Juno");
    }

    fn info(player: &str, list: &[(u64, &str)]) -> serde_json::Value {
        let request = format!(r#"{{"player_id":"{player}"}}"#);
        let reply: serde_json::Value = serde_json::from_str(&player_info(&request, list)).unwrap();
        assert_eq!(reply["result"], 0);
        reply["body"].clone()
    }

    #[test]
    fn crew_data_comes_back_as_it_was_set() {
        let _one = CREW_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let body = |path, request| serde_json::from_str::<serde_json::Value>(&answer(path, request)).unwrap();
        answer("/party/create", "null");
        let first = body("/party/set_global_custom_data", r#"{"global_custom_data":"ship-A#x","party_id":"crew-1"}"#);
        assert_eq!(first["body"]["global_custom_data"], "ship-A#x");
        // the game replaces all it knows with each reply, so the other half comes along
        let both = body("/party/set_player_custom_data", r#"{"party_id":"crew-1","player_custom_data":"isReady=true"}"#);
        assert_eq!(both["result"], 0);
        assert_eq!(both["body"]["global_custom_data"], "ship-A#x");
        assert_eq!(both["body"]["player_custom_data"]["1000001"], "isReady=true");
        assert!(both["body"]["version"].as_u64() > first["body"]["version"].as_u64());
        // a new crew starts empty
        answer("/party/create", "null");
        let fresh = body("/party/set_player_custom_data", r#"{"player_custom_data":"isReady=false"}"#);
        assert_eq!(fresh["body"]["global_custom_data"], "");
    }

    #[test]
    fn you_are_the_captain_of_the_crew_you_create() {
        let _one = CREW_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let v: serde_json::Value = serde_json::from_str(&answer("/party/create", "null")).unwrap();
        let party = &v["body"]["party_info"];
        assert_eq!(party["leader"]["player_id"], "1000001");
        assert_eq!(party["members"].as_array().unwrap().len(), 1);
        assert_eq!(party["members"][0]["player_id"], "1000001");
    }

    #[test]
    fn requests_with_nothing_to_report_get_a_null_body() {
        for path in ["/party/leave", "/party/dismiss", "/party/invite", "/party/kick", "/party/transfer_leader"] {
            let v: serde_json::Value = serde_json::from_str(&answer(path, "null")).unwrap();
            assert_eq!(v["result"], 0, "{path}");
            assert!(v["body"].is_null(), "{path}");
        }
    }

    #[test]
    fn the_canned_answers_are_json() {
        for one in [ONLINE, DONE, EMPTY] {
            assert_eq!(serde_json::from_str::<serde_json::Value>(one).unwrap()["result"], 0);
        }
    }

    #[test]
    fn only_requests_about_the_player_leave_the_pc() {
        assert!(forwards("/friend/get_friend_list") && forwards("/auth/authentication"));
        assert!(!forwards("/dr/metrics") && !forwards("/msgsvr/get_im_offline_personal_msg") && !forwards("/wsproxy"));
    }
}
