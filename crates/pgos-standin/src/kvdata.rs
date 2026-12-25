//! What the game tells the server about a player (look, ship, level, stats), kept and given back.
//! The game saves one value with `set_one_player_kvdata`, or many with `set_player_kvdata`, and reads
//! them with `get_player_group_kvdata`, all as strings.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// Where it is kept, from the project folder: player id, then key, then value.
pub const FILE: &str = "backend/pgos_kvdata.json";

pub struct Store {
    file: PathBuf,
    /// The `Seq` of the newest save per player and key, so one that arrives late cannot undo it. Also the lock
    /// for the file.
    seen: Mutex<HashMap<(String, String), u64>>,
}

impl Store {
    pub fn new(file: PathBuf) -> Self {
        Store { file, seen: Mutex::default() }
    }

    /// The reply to `path` if it is about player values; `raw` is the whole request.
    pub fn answer(&self, path: &str, raw: &str) -> Option<String> {
        let (head, body) = raw.split_once("\r\n\r\n")?;
        let request: Value = serde_json::from_str(body).unwrap_or_default();
        let header = |name: &str| {
            let line = head.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'));
            line.map(str::trim).filter(|v| !v.is_empty())
        };
        let player = || header("PlayerId").map_or_else(crate::forward::you_id, str::to_string);
        let seq = header("Seq").and_then(|s| s.parse().ok()).unwrap_or(0);
        match path {
            // a new game run numbers its requests from the start again
            "/auth/authentication" => {
                self.seen.lock().unwrap_or_else(|e| e.into_inner()).clear();
                None
            }
            "/player/set_one_player_kvdata" => {
                let one = request["key"].as_str().map(|k| (k.to_string(), request["value"].clone()));
                self.save(player(), seq, one.into_iter().collect());
                Some(nakama_protocol::pgos::body_for(path))
            }
            "/player/set_player_kvdata" => {
                let many = request["data"].as_object().cloned().unwrap_or_default();
                self.save(player(), seq, many.into_iter().collect());
                Some(nakama_protocol::pgos::body_for(path))
            }
            "/player/get_player_group_kvdata" => {
                let mut reply: Value = serde_json::from_str(&nakama_protocol::pgos::body_for(path)).ok()?;
                let asked = request["player_id"].as_str().map_or_else(player, str::to_string);
                let _lock = self.seen.lock().unwrap_or_else(|e| e.into_inner());
                if let (Some(out), Some(kept)) = (reply["body"]["kvdata"].as_object_mut(), self.read()[&asked].as_object()) {
                    let kept = kept.iter().filter_map(|(k, v)| Some((k.clone(), nakama_protocol::pgos::kv(v.as_str()?))));
                    out.extend(kept);
                }
                reply["body"]["player_id"] = asked.into();
                Some(reply.to_string())
            }
            _ => None,
        }
    }

    fn read(&self) -> Value {
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_else(|_| json!({}))
    }

    fn save(&self, player: String, seq: u64, values: Vec<(String, Value)>) {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.read();
        let Some(all_players) = all.as_object_mut() else { return };
        let kept = all_players.entry(player.clone()).or_insert_with(|| Value::Object(Map::new()));
        let Some(kept) = kept.as_object_mut() else { return };
        for (key, value) in values {
            let newest = seen.entry((player.clone(), key.clone())).or_insert(0);
            // the game reads every value as a string
            if value.is_string() && seq >= *newest {
                *newest = seq;
                kept.insert(key, value);
            }
        }
        // whole file or nothing, so a crash cannot leave half of it
        let tmp = self.file.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, all.to_string()).and_then(|()| std::fs::rename(&tmp, &self.file)) {
            eprintln!("pgos-standin: cannot write {}: {e}", self.file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn store(name: &str) -> Store {
        let file = std::env::temp_dir().join(format!("pgos-kvdata-{}-{name}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        Store::new(file)
    }

    fn request(seq: u32, player: &str, body: &str) -> String {
        format!("POST / HTTP/1.1\r\nPlayerId:{player}\r\nSeq:{seq}\r\n\r\n{body}")
    }

    fn set_one(s: &Store, seq: u32, key: &str, value: &str) {
        let body = json!({"key": key, "value": value}).to_string();
        let reply = s.answer("/player/set_one_player_kvdata", &request(seq, "1000001", &body)).unwrap();
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["result"], 0);
        assert!(reply["body"].is_null(), "{reply}");
    }

    fn card(s: &Store, player: &str) -> Value {
        let body = json!({"group_name": "PlayerProfile", "player_id": player}).to_string();
        let reply = s.answer("/player/get_player_group_kvdata", &request(1, "1000001", &body)).unwrap();
        let kvdata = serde_json::from_str::<Value>(&reply).unwrap()["body"]["kvdata"].clone();
        // the SDK reads `value` out of each entry; a bare string reaches the game empty
        let entries = kvdata.as_object().unwrap().iter().map(|(key, entry)| {
            assert_eq!(entry["type"], 0, "{key}: {entry}");
            (key.clone(), entry["value"].clone())
        });
        Value::Object(entries.collect())
    }

    #[test]
    fn a_saved_look_comes_back_and_the_rest_keep_their_defaults() {
        let s = store("look");
        set_one(&s, 10001, "mylook", "1-6-M1Helmet--");
        assert_eq!(card(&s, "1000001")["mylook"], "1-6-M1Helmet--");
        assert_eq!(card(&s, "1000001")["level"], "1");
        // somebody else's card is not yours
        assert_ne!(card(&s, "2000001")["mylook"], "1-6-M1Helmet--");
    }

    /// The SDK's reply struct is `player_id` and `kvdata` (pgos_client.dll `FUN_1803e91a0`).
    #[test]
    fn the_card_reply_says_whose_it_is() {
        let s = store("whose");
        let body = r#"{"group_name":"PlayerProfile","player_id":"2000001"}"#;
        let reply = s.answer("/player/get_player_group_kvdata", &request(1, "1000001", body)).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["body"]["player_id"], "2000001");
    }

    #[test]
    fn many_values_at_once_are_kept_across_a_restart() {
        let s = store("many");
        let body = r#"{"data":{"deaths":"7","level":"11","ship":"FrigateStarter_Ship"}}"#;
        s.answer("/player/set_player_kvdata", &request(10003, "1000001", body)).unwrap();
        let again = Store::new(s.file.clone());
        assert_eq!(card(&again, "1000001")["deaths"], "7");
        assert_eq!(card(&again, "1000001")["level"], "11");
        assert_eq!(card(&again, "1000001")["ship"], "FrigateStarter_Ship");
    }

    /// The game sends several saves at once and they arrive in any order (capture run50: Seq 10057
    /// landed after 10061).
    #[test]
    fn a_late_older_save_does_not_win() {
        let s = store("late");
        set_one(&s, 10061, "mylook", "new");
        set_one(&s, 10057, "mylook", "old");
        assert_eq!(card(&s, "1000001")["mylook"], "new");
        // a new game run counts from the start again
        assert!(s.answer("/auth/authentication", &request(10000, "", "{}")).is_none());
        set_one(&s, 10005, "mylook", "next run");
        assert_eq!(card(&s, "1000001")["mylook"], "next run");
    }

    #[test]
    fn a_save_without_a_player_header_is_yours() {
        let s = store("nohead");
        let raw = "POST / HTTP/1.1\r\nSeq:1\r\n\r\n{\"data\":{\"level\":\"3\"}}";
        s.answer("/player/set_player_kvdata", raw).unwrap();
        assert_eq!(card(&s, "1000001")["level"], "3");
    }
}
