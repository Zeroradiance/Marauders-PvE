//! Records and tournaments as Nakama's REST replies spell them (`api.LeaderboardRecord`,
//! `api.Tournament`): protobuf JSON, where times are RFC3339 strings and 64-bit numbers are strings.
//! The game drops a whole reply over one wrong type.

use serde::Serialize;
use serde_json::{json, Value};

/// A 64-bit number from a request body: protobuf JSON sends it as a string.
pub fn int64(v: Option<&Value>) -> i64 {
    v.and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(0)
}

/// The store keeps seconds; 0 means "none" and the field is left out.
fn time(fields: &mut serde_json::Map<String, Value>, from: &str, to: &str) {
    let secs = fields.remove(from).and_then(|v| v.as_i64()).unwrap_or(0);
    if secs > 0 {
        fields.insert(to.into(), json!(nakama_protocol::rfc3339(secs as u64 * 1000)));
    }
}

pub fn record(record: &impl Serialize, leaderboard_id: &str) -> Value {
    let mut v = json!(record);
    if let Some(fields) = v.as_object_mut() {
        fields.insert("leaderboard_id".into(), json!(leaderboard_id));
        for name in ["score", "subscore"] {
            let n = int64(fields.get(name));
            fields.insert(name.into(), json!(n.to_string()));
        }
        time(fields, "create_time", "create_time");
        time(fields, "update_time", "update_time");
        time(fields, "expiry", "expiry_time");
    }
    v
}

pub fn records(list: &[impl Serialize], leaderboard_id: &str) -> Vec<Value> {
    list.iter().map(|r| record(r, leaderboard_id)).collect()
}

pub fn tournament(tournament: &impl Serialize) -> Value {
    let mut v = json!(tournament);
    if let Some(fields) = v.as_object_mut() {
        for name in ["create_time", "start_time", "end_time"] {
            time(fields, name, name);
        }
    }
    v
}
