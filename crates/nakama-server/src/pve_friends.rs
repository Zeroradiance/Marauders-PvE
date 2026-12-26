//! Friends between accounts, answered to the game's own side bar. Who is asking comes from the sign-in token only,
//! never from an id the game sends. Reply shapes are what `pgos_client.dll` parses; live updates queue here until the
//! player's stand-in asks for them (`/pve/events`) and puts them on the game's socket.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nakama_storage::{StorageOpWrite, StorageService};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::accounts::{Accounts, Player, OWNER};

const COLLECTION: &str = "friends";
const KEY: &str = "all";
/// Friends and open requests one player can have, so a script can't grow the file for ever.
const MOST: usize = 200;
const WAITING_EVENTS: usize = 50;
/// The stand-in asks for events every 2 s while the game's socket is open; this long without and they are gone.
const ONLINE_FOR: Duration = Duration::from_secs(8);

#[derive(Serialize, Deserialize, Default)]
struct Book {
    friends: Vec<Friendship>,
    requests: Vec<Ask>,
    /// (who blocked, whom)
    #[serde(default)]
    blocked: Vec<(u64, u64)>,
}

impl Book {
    /// A request from someone its receiver has blocked: the sender still sees it as sent, the receiver never does.
    fn hidden(&self, r: &Ask) -> bool {
        self.blocked.contains(&(r.to, r.from))
    }

    fn received<'a>(&'a self, by: u64) -> impl Iterator<Item = &'a Ask> {
        self.requests.iter().filter(move |r| r.to == by && !self.hidden(r))
    }
}

#[derive(Serialize, Deserialize)]
struct Friendship {
    a: u64,
    b: u64,
    since: u64,
}

impl Friendship {
    fn other(&self, me: u64) -> Option<u64> {
        if self.a == me {
            Some(self.b)
        } else if self.b == me {
            Some(self.a)
        } else {
            None
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Ask {
    from: u64,
    to: u64,
    message: String,
    time: u64,
}

pub struct Friends {
    storage: Arc<StorageService>,
    /// Held across every read-change-write.
    write: Mutex<()>,
    events: Mutex<HashMap<u64, Vec<Value>>>,
    /// When each player who is on was last heard from.
    seen: Mutex<HashMap<u64, Instant>>,
    /// The last `presence_seq` sent: the game drops a presence change that is not newer than the one before.
    seq: AtomicU64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A `PlayerInfo` (parser `FUN_180072920`): ids and platform are strings. The stand-in fills the picture.
fn info(p: &Player) -> Value {
    json!({
        "player_id": p.number.to_string(), "display_name": p.username, "avatar_uri": "",
        "account_provider": 5, "account_platform": "5", "custom_info": {}
    })
}

/// `EClientOnlineStatus`: 1 is Online, 0 Offline.
fn presence(online: bool) -> Value {
    json!({"status": u8::from(online), "presence": ""})
}

fn ok(body: Value) -> String {
    json!({"result": 0, "msg": "success", "body": body}).to_string()
}

fn refused(why: &str) -> String {
    json!({"result": 1, "msg": why, "body": null}).to_string()
}

impl Friends {
    pub fn new(storage: Arc<StorageService>) -> Self {
        Self { storage, write: Mutex::new(()), events: Mutex::default(), seen: Mutex::default(), seq: AtomicU64::new(0) }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.write.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn book(&self) -> Book {
        self.storage.read(OWNER, COLLECTION, KEY).and_then(|o| serde_json::from_value(o.value).ok()).unwrap_or_default()
    }

    fn save(&self, book: &Book) {
        let op = StorageOpWrite {
            owner_id: OWNER.to_string(),
            collection: COLLECTION.to_string(),
            key: KEY.to_string(),
            value: serde_json::to_value(book).expect("the friends book serialises"),
            version: String::new(),
            permission_read: Some(false),
            permission_write: Some(false),
        };
        self.storage.write_objects(&[op], true).expect("an authoritative write is not refused");
    }

    fn tell(&self, player: u64, kind: &str, body: Value) {
        let mut all = self.events.lock().unwrap_or_else(|e| e.into_inner());
        let queue = all.entry(player).or_default();
        if queue.len() >= WAITING_EVENTS {
            queue.remove(0);
        }
        queue.push(json!({"service": "friend", "type": kind, "body": body}));
    }

    fn online(&self, player: u64) -> bool {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).get(&player).is_some_and(|t| t.elapsed() < ONLINE_FOR)
    }

    /// `me` is here. Friends hear about it when that is news, and about anyone who has stopped asking.
    pub fn beat(&self, accounts: &Accounts, me: u64, at: Instant) {
        let (came, gone) = {
            let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            let came = seen.insert(me, at).is_none();
            let gone: Vec<u64> =
                seen.iter().filter(|(_, t)| at.saturating_duration_since(**t) > ONLINE_FOR).map(|(p, _)| *p).collect();
            gone.iter().for_each(|p| {
                seen.remove(p);
            });
            (came, gone)
        };
        if !came && gone.is_empty() {
            return;
        }
        let players = accounts.list();
        let _one = self.lock();
        let book = self.book();
        let changed = gone.iter().map(|p| (*p, false)).chain(came.then_some((me, true)));
        for (player, on) in changed {
            let Some(p) = players.iter().find(|p| p.number == player) else { continue };
            for friend in book.friends.iter().filter_map(|f| f.other(player)) {
                self.tell_presence(friend, p, on);
            }
        }
    }

    /// Only to someone who is on: whoever comes later gets it with their friends list.
    fn tell_presence(&self, to: u64, about: &Player, online: bool) {
        if !self.seen.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&to) {
            return;
        }
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1);
        let last = self.seq.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |last| Some(ms.max(last + 1)));
        let seq = ms.max(last.unwrap_or_default() + 1);
        self.tell(to, "OnFriendPresenceChanged", json!({
            "player_id": about.number.to_string(), "player_presence": presence(online), "presence_seq": seq
        }));
    }

    /// The live updates waiting for `me`, taken off the queue.
    pub fn take_events(&self, me: u64) -> Vec<Value> {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).remove(&me).unwrap_or_default()
    }

    /// The reply to one of the game's requests, or None when this module has nothing to say about `path`.
    pub fn answer(&self, accounts: &Accounts, me: &Player, path: &str, body: &[u8]) -> Option<String> {
        let ask: Value = serde_json::from_slice(body).unwrap_or_default();
        let them = ask["player_id"].as_str().and_then(|s| s.parse::<u64>().ok());
        // deleted and disabled accounts drop out of every list
        let players: HashMap<u64, Player> =
            accounts.list().into_iter().filter(|p| !p.disabled).map(|p| (p.number, p)).collect();
        let _one = self.lock();
        let mut book = self.book();
        let me_n = me.number;
        let waiting = |book: &Book| book.received(me_n).count();
        // nobody learns when the other blocked them, or whom they blocked themselves
        let shown = |book: &Book, them: u64| {
            !book.blocked.contains(&(me_n, them)) && !book.blocked.contains(&(them, me_n)) && self.online(them)
        };
        Some(match path {
            "/friend/get_friend_list" => {
                let list: Vec<Value> = book
                    .friends
                    .iter()
                    .filter_map(|f| Some((players.get(&f.other(me_n)?)?, f.since)))
                    .map(|(p, since)| {
                        json!({
                            "player_info": info(p), "player_presence": presence(shown(&book, p.number)),
                            "relationship_info": {"is_friend": true, "is_blocked": false, "friend_remark": "", "befriend_time": since},
                            "last_play_time": 0
                        })
                    })
                    .collect();
                ok(json!({ "friend_info_list": list }))
            }
            "/friend/get_received_friend_requests" | "/friend/get_sent_friend_requests" => {
                let received = path.contains("received");
                let list: Vec<Value> = book
                    .requests
                    .iter()
                    .filter(|r| if received { r.to == me_n && !book.hidden(r) } else { r.from == me_n })
                    .filter_map(|r| {
                        let other = players.get(&if received { r.from } else { r.to })?;
                        Some(json!({"player_info": info(other), "message": r.message, "created_time": r.time}))
                    })
                    .collect();
                ok(json!({ "friend_request_info_list": list }))
            }
            "/friend/add_friend_request" => {
                let Some(them) = them.filter(|t| *t != me_n && players.contains_key(t)) else {
                    return Some(refused("No such player."));
                };
                if book.blocked.contains(&(me_n, them)) {
                    return Some(refused("Unblock this player first."));
                }
                if book.friends.iter().any(|f| f.other(me_n) == Some(them)) {
                    return Some(refused("Already your friend."));
                }
                if book.requests.iter().any(|r| r.from == them && r.to == me_n) {
                    // they asked first: asking back is saying yes
                    self.befriend(&mut book, me, them);
                } else if !book.requests.iter().any(|r| r.from == me_n && r.to == them) {
                    let mine = book.requests.iter().filter(|r| r.from == me_n).count();
                    let theirs = book.requests.iter().filter(|r| r.to == them).count();
                    if mine >= MOST || theirs >= MOST {
                        return Some(refused("Too many friend requests."));
                    }
                    let message: String = ask["message"].as_str().unwrap_or_default().chars().take(200).collect();
                    let request = Ask { from: me_n, to: them, message, time: now() };
                    book.requests.push(request.clone());
                    self.save(&book);
                    if !book.hidden(&request) {
                        self.tell(them, "OnFriendRequest", json!({
                            "friend_request_info": {"player_info": info(me), "message": request.message, "created_time": request.time},
                            "total_received_num": book.received(them).count()
                        }));
                    }
                }
                ok(Value::Null)
            }
            "/friend/accept_friend_request" => {
                let Some(from) = them.filter(|t| book.received(me_n).any(|r| r.from == *t)) else {
                    return Some(refused("No such request."));
                };
                let Some(p) = players.get(&from) else { return Some(refused("No such player.")) };
                if book.friends.iter().filter(|f| f.other(me_n).is_some()).count() >= MOST {
                    return Some(refused("Your friends list is full."));
                }
                self.befriend(&mut book, me, from);
                ok(json!({
                    "friend_info": {"player_info": info(p), "player_presence": presence(shown(&book, from)), "remark": ""},
                    "total_received_num": waiting(&book)
                }))
            }
            "/friend/reject_friend_request" => {
                book.requests.retain(|r| !(Some(r.from) == them && r.to == me_n));
                self.save(&book);
                ok(json!({ "total_received_num": waiting(&book) }))
            }
            "/friend/del_sent_friend_request" => {
                book.requests.retain(|r| !(r.from == me_n && Some(r.to) == them));
                self.save(&book);
                ok(Value::Null)
            }
            "/friend/remove_friend" => {
                if them.is_some_and(|them| self.unfriend(&mut book, me, them)) {
                    self.save(&book);
                }
                ok(Value::Null)
            }
            "/player/add_to_blocklist" => {
                let Some(them) = them.filter(|t| *t != me_n && players.contains_key(t)) else {
                    return Some(refused("No such player."));
                };
                if !book.blocked.contains(&(me_n, them)) {
                    if book.blocked.iter().filter(|b| b.0 == me_n).count() >= MOST {
                        return Some(refused("Your blocked list is full."));
                    }
                    book.blocked.push((me_n, them));
                    self.unfriend(&mut book, me, them);
                    book.requests.retain(|r| !((r.from == me_n && r.to == them) || (r.from == them && r.to == me_n)));
                    self.save(&book);
                }
                ok(Value::Null)
            }
            "/player/remove_from_blocklist" => {
                // what they asked while blocked does not turn up now
                book.requests.retain(|r| !(r.to == me_n && Some(r.from) == them && book.blocked.contains(&(me_n, r.from))));
                book.blocked.retain(|b| !(b.0 == me_n && Some(b.1) == them));
                self.save(&book);
                ok(Value::Null)
            }
            "/player/get_blocklist" => {
                let list: Vec<Value> = book
                    .blocked
                    .iter()
                    .filter(|b| b.0 == me_n)
                    .filter_map(|b| players.get(&b.1))
                    .map(|p| json!({"player_info": info(p), "player_presence": presence(false)}))
                    .collect();
                ok(json!({ "info_list": list }))
            }
            "/player/search_player" => {
                let key = ask["search_key"].as_str().unwrap_or_default().trim().to_ascii_lowercase();
                let offset = ask["offset"].as_u64().unwrap_or(0) as usize;
                let count = ask["count"].as_u64().filter(|n| *n > 0).unwrap_or(20).min(50) as usize;
                let mut found: Vec<&Player> = players
                    .values()
                    .filter(|p| p.number != me_n && !key.is_empty())
                    .filter(|p| p.username.to_ascii_lowercase().contains(&key) || p.number.to_string() == key)
                    .collect();
                found.sort_by_key(|p| p.number);
                let list: Vec<Value> = found
                    .into_iter()
                    .skip(offset)
                    .take(count)
                    .map(|p| {
                        let friend = book.friends.iter().any(|f| f.other(me_n) == Some(p.number));
                        json!({"player_info": info(p), "player_presence": presence(shown(&book, p.number)), "remark": "", "is_friend": friend, "is_blocked": book.blocked.contains(&(me_n, p.number))})
                    })
                    .collect();
                ok(json!({ "info_list": list }))
            }
            "/player/get_presence" => ok(presence(shown(&book, them?))),
            "/player/get_player_presence" => {
                let ids = ask["player_ids"].as_array().map(Vec::as_slice).unwrap_or_default();
                let data: serde_json::Map<String, Value> = ids
                    .iter()
                    .filter_map(|id| id.as_str()?.parse::<u64>().ok())
                    .filter(|id| players.contains_key(id))
                    .map(|id| (id.to_string(), presence(shown(&book, id))))
                    .collect();
                ok(json!({"data": data, "fail_players": []}))
            }
            // your own card is answered elsewhere
            "/player/get_player_info" => ok(info(players.get(&them.filter(|t| *t != me_n)?)?)),
            _ => return None,
        })
    }

    /// Ends the friendship if there is one, and tells `them`. The caller saves.
    fn unfriend(&self, book: &mut Book, me: &Player, them: u64) -> bool {
        let before = book.friends.len();
        book.friends.retain(|f| f.other(me.number) != Some(them));
        let ended = book.friends.len() != before;
        if ended {
            self.tell(them, "OnFriendRemoved", json!({ "player_info": info(me) }));
        }
        ended
    }

    /// `me` and `them` are friends from now on; any request between them is settled and `them` hears it.
    fn befriend(&self, book: &mut Book, me: &Player, them: u64) {
        book.requests.retain(|r| !((r.from == me.number && r.to == them) || (r.from == them && r.to == me.number)));
        book.friends.push(Friendship { a: me.number, b: them, since: now() });
        self.save(book);
        self.tell(them, "OnAddFriendResponse", json!({ "player_info": info(me) }));
        if self.online(me.number) {
            self.tell_presence(them, me, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    struct World {
        accounts: Accounts,
        friends: Friends,
        storage: Arc<StorageService>,
        ann: Player,
        bob: Player,
    }

    fn world() -> World {
        let storage = Arc::new(StorageService::new());
        let accounts = Accounts::new(storage.clone());
        let ann = accounts.register("Ann", "password1").unwrap().0;
        let bob = accounts.register("Bobby", "password1").unwrap().0;
        World { friends: Friends::new(storage.clone()), accounts, storage, ann, bob }
    }

    impl World {
        fn ask(&self, who: &Player, path: &str, body: Value) -> Value {
            let reply = self.friends.answer(&self.accounts, who, path, body.to_string().as_bytes()).unwrap();
            serde_json::from_str(&reply).unwrap()
        }
        fn list(&self, who: &Player, what: &str, key: &str) -> Vec<Value> {
            self.ask(who, what, Value::Null)["body"][key].as_array().unwrap().clone()
        }
        fn friends_of(&self, who: &Player) -> Vec<Value> {
            self.list(who, "/friend/get_friend_list", "friend_info_list")
        }
        fn received(&self, who: &Player) -> Vec<Value> {
            self.list(who, "/friend/get_received_friend_requests", "friend_request_info_list")
        }
        fn sent(&self, who: &Player) -> Vec<Value> {
            self.list(who, "/friend/get_sent_friend_requests", "friend_request_info_list")
        }
        fn kinds(&self, who: &Player) -> Vec<String> {
            self.friends.take_events(who.number).iter().map(|e| e["type"].as_str().unwrap().to_string()).collect()
        }
    }

    fn id(p: &Player) -> Value {
        json!({ "player_id": p.number.to_string() })
    }

    #[test]
    fn find_send_accept_and_remove() {
        let w = world();
        let found = w.ask(&w.ann, "/player/search_player", json!({"search_key": "bob", "offset": 0, "count": 10}));
        let found = found["body"]["info_list"].as_array().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["player_info"]["display_name"], "Bobby");
        assert_eq!(found[0]["is_friend"], false);

        let mut add = id(&w.bob);
        add["message"] = json!("hi");
        assert!(w.ask(&w.ann, "/friend/add_friend_request", add.clone())["body"].is_null());
        assert_eq!(w.sent(&w.ann).len(), 1);
        let got = w.received(&w.bob);
        assert_eq!(got[0]["player_info"]["player_id"], w.ann.number.to_string());
        assert_eq!(got[0]["message"], "hi");
        let event = &w.friends.take_events(w.bob.number)[0];
        assert_eq!(event["type"], "OnFriendRequest");
        assert_eq!(event["body"]["total_received_num"], 1);
        assert!(w.friends_of(&w.bob).is_empty());

        let done = w.ask(&w.bob, "/friend/accept_friend_request", id(&w.ann));
        assert_eq!(done["result"], 0);
        assert_eq!(done["body"]["friend_info"]["player_info"]["display_name"], "Ann");
        assert_eq!(done["body"]["total_received_num"], 0);
        assert_eq!(w.friends_of(&w.ann)[0]["player_info"]["display_name"], "Bobby");
        assert_eq!(w.friends_of(&w.bob)[0]["relationship_info"]["is_friend"], true);
        assert_eq!(w.kinds(&w.ann), ["OnAddFriendResponse"]);
        assert!(w.received(&w.bob).is_empty() && w.sent(&w.ann).is_empty());

        // it is still there after a restart
        let again = Friends::new(w.storage.clone());
        assert!(again.answer(&w.accounts, &w.ann, "/friend/get_friend_list", b"null").unwrap().contains("Bobby"));

        assert_eq!(w.ask(&w.bob, "/friend/remove_friend", id(&w.ann))["result"], 0);
        assert!(w.friends_of(&w.ann).is_empty());
        assert_eq!(w.kinds(&w.ann), ["OnFriendRemoved"]);
    }

    #[test]
    fn reject_and_take_back() {
        let w = world();
        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        assert_eq!(w.ask(&w.bob, "/friend/reject_friend_request", id(&w.ann))["body"]["total_received_num"], 0);
        assert!(w.received(&w.bob).is_empty() && w.sent(&w.ann).is_empty() && w.friends_of(&w.bob).is_empty());

        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        w.ask(&w.ann, "/friend/del_sent_friend_request", id(&w.bob));
        assert!(w.received(&w.bob).is_empty());
    }

    #[test]
    fn nobody_is_forced_into_a_friendship() {
        let w = world();
        // accepting what was never asked, adding yourself or a number that is no one
        assert_ne!(w.ask(&w.bob, "/friend/accept_friend_request", id(&w.ann))["result"], 0);
        assert_ne!(w.ask(&w.ann, "/friend/add_friend_request", id(&w.ann))["result"], 0);
        assert_ne!(w.ask(&w.ann, "/friend/add_friend_request", json!({"player_id": "42"}))["result"], 0);
        // the sender cannot accept their own request
        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        assert_ne!(w.ask(&w.ann, "/friend/accept_friend_request", id(&w.bob))["result"], 0);
        assert!(w.friends_of(&w.ann).is_empty());
    }

    #[test]
    fn asking_back_is_a_yes_and_gone_accounts_drop_out() {
        let w = world();
        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        w.ask(&w.bob, "/friend/add_friend_request", id(&w.ann));
        assert_eq!(w.friends_of(&w.ann).len(), 1);
        w.accounts.set_disabled(&w.bob.id, true).unwrap();
        assert!(w.friends_of(&w.ann).is_empty());
    }

    #[test]
    fn a_blocked_player_is_dropped_and_cannot_ask_again() {
        let w = world();
        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        w.ask(&w.bob, "/friend/accept_friend_request", id(&w.ann));
        w.friends.take_events(w.ann.number);
        w.friends.take_events(w.bob.number); // Ann's first request
        assert!(w.ask(&w.bob, "/player/add_to_blocklist", id(&w.ann))["body"].is_null());
        assert!(w.friends_of(&w.ann).is_empty() && w.friends_of(&w.bob).is_empty());
        assert_eq!(w.kinds(&w.ann), ["OnFriendRemoved"]);
        assert_eq!(w.list(&w.bob, "/player/get_blocklist", "info_list")[0]["player_info"]["display_name"], "Ann");
        assert!(w.list(&w.ann, "/player/get_blocklist", "info_list").is_empty());
        // Ann's request looks sent (it stays in her sent list) but never arrives
        assert_eq!(w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob))["result"], 0);
        assert_eq!(w.sent(&w.ann).len(), 1);
        assert!(w.received(&w.bob).is_empty() && w.kinds(&w.bob).iter().all(|k| k != "OnFriendRequest"));
        assert_ne!(w.ask(&w.bob, "/friend/accept_friend_request", id(&w.ann))["result"], 0);
        assert_ne!(w.ask(&w.bob, "/friend/add_friend_request", id(&w.ann))["result"], 0);

        w.ask(&w.bob, "/player/remove_from_blocklist", id(&w.ann));
        assert!(w.list(&w.bob, "/player/get_blocklist", "info_list").is_empty());
        // what was asked while blocked does not turn up afterwards
        assert!(w.received(&w.bob).is_empty() && w.sent(&w.ann).is_empty());
        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        assert_eq!(w.received(&w.bob).len(), 1);
    }

    #[test]
    fn friends_see_who_is_online() {
        let w = world();
        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        w.ask(&w.bob, "/friend/accept_friend_request", id(&w.ann));
        w.friends.take_events(w.ann.number);
        w.friends.take_events(w.bob.number);
        let status = |who: &Player| w.friends_of(who)[0]["player_presence"]["status"].clone();
        let start = Instant::now();

        w.friends.beat(&w.accounts, w.ann.number, start);
        assert_eq!(status(&w.bob), 1);
        assert_eq!(status(&w.ann), 0);
        assert!(w.friends.take_events(w.bob.number).is_empty(), "nothing waits for someone who is away");

        w.friends.beat(&w.accounts, w.bob.number, start);
        let came = w.friends.take_events(w.ann.number).remove(0);
        assert_eq!((came["service"].as_str(), came["type"].as_str()), (Some("friend"), Some("OnFriendPresenceChanged")));
        assert_eq!(came["body"]["player_id"], w.bob.number.to_string());
        assert_eq!(came["body"]["player_presence"]["status"], 1);
        // a second poll says nothing new
        w.friends.beat(&w.accounts, w.bob.number, start + Duration::from_secs(2));
        assert!(w.friends.take_events(w.ann.number).is_empty());

        // Bob stops asking: Ann hears it on a later poll, with a higher number than before
        w.friends.beat(&w.accounts, w.ann.number, start + ONLINE_FOR + Duration::from_secs(3));
        let went = w.friends.take_events(w.ann.number).remove(0);
        assert_eq!(went["body"]["player_presence"]["status"], 0);
        assert!(went["body"]["presence_seq"].as_u64() > came["body"]["presence_seq"].as_u64());
    }

    #[test]
    fn presence_answers_and_a_new_friend_show_as_online() {
        let w = world();
        w.friends.beat(&w.accounts, w.bob.number, Instant::now());
        w.friends.beat(&w.accounts, w.ann.number, Instant::now());
        let ids = json!({"player_ids": [w.bob.number.to_string(), "3000002"]});
        let batch = w.ask(&w.ann, "/player/get_player_presence", ids.clone());
        assert_eq!(batch["body"]["data"][w.bob.number.to_string()]["status"], 1);
        assert!(batch["body"]["data"]["3000002"].is_null());
        assert_eq!(w.ask(&w.ann, "/player/get_presence", id(&w.bob))["body"]["status"], 1);

        w.ask(&w.ann, "/friend/add_friend_request", id(&w.bob));
        w.friends.take_events(w.ann.number);
        w.ask(&w.bob, "/friend/accept_friend_request", id(&w.ann));
        assert_eq!(w.kinds(&w.ann), ["OnAddFriendResponse", "OnFriendPresenceChanged"]);

        // blocked either way, you learn nothing
        w.ask(&w.bob, "/player/add_to_blocklist", id(&w.ann));
        assert_eq!(w.ask(&w.ann, "/player/get_presence", id(&w.bob))["body"]["status"], 0);
        assert_eq!(w.ask(&w.bob, "/player/get_presence", id(&w.ann))["body"]["status"], 0);
    }

    #[test]
    fn other_requests_are_left_to_the_canned_answers() {
        let w = world();
        let answer = |path, body: Value| w.friends.answer(&w.accounts, &w.ann, path, body.to_string().as_bytes());
        assert_eq!(answer("/player/get_player_detail", Value::Null), None);
        assert_eq!(answer("/player/get_player_info", id(&w.ann)), None);
        assert!(answer("/player/get_player_info", id(&w.bob)).unwrap().contains("Bobby"));
    }
}
