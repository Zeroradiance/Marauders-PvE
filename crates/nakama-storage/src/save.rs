//! The host player's objects live in the save in play (`backend/state.json`, the upstream stand-in's layout:
//! `storage.<collection>.<key>`), not in the server's own store: the launcher swaps that file to change save.

use std::path::{Path, PathBuf};

use nakama_protocol::{millis_from_rfc3339, rfc3339, StorageObject, SAVE_FILE};
use serde_json::{json, Value};

/// Server-wide, not the player's.
const PUBLIC: &str = "public";

pub(crate) struct Save {
    /// `<user>.`, the start of every store key that is the player's.
    prefix: String,
    path: PathBuf,
}

impl Save {
    pub fn new(user: &str, path: &Path) -> Self {
        Save { prefix: format!("{user}."), path: path.to_path_buf() }
    }

    /// `(collection, key)` when this store key belongs in the save.
    pub fn owns<'a>(&self, object_key: &'a str) -> Option<(&'a str, &'a str)> {
        let (collection, key) = object_key.strip_prefix(&self.prefix)?.split_once('.')?;
        (collection != PUBLIC).then_some((collection, key))
    }

    fn read(&self) -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(&self.path).ok()?).ok()
    }

    pub fn get(&self, collection: &str, key: &str) -> Option<String> {
        let doc = self.read()?;
        let entry = doc["storage"][collection].get(key)?;
        let value = match &entry["value"] {
            Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| entry["value"].clone()),
            other => other.clone(),
        };
        let time = |name: &str| entry[name].as_str().map_or(0, millis_from_rfc3339);
        let allowed = |name: &str, yes: i64| entry[name].as_i64().map(|n| n == yes);
        serde_json::to_string(&StorageObject {
            collection: collection.to_string(),
            key: key.to_string(),
            version: entry["version"].as_str().unwrap_or("").to_string(),
            value,
            permission_read: allowed("permission_read", 2),
            permission_write: allowed("permission_write", 1),
            create_time: time("create_time"),
            update_time: time("update_time"),
        })
        .ok()
    }

    pub fn keys(&self, prefix: &str) -> Vec<String> {
        let Some(doc) = self.read() else { return Vec::new() };
        let Some(storage) = doc["storage"].as_object() else { return Vec::new() };
        storage
            .iter()
            .filter(|(collection, _)| *collection != PUBLIC)
            .filter_map(|(collection, entries)| Some((collection, entries.as_object()?)))
            .flat_map(|(collection, entries)| {
                entries.keys().map(move |key| format!("{}{collection}.{key}", self.prefix))
            })
            .filter(|k| k.starts_with(prefix))
            .collect()
    }

    /// Stores (`Some`) or removes (`None`) one object; false when the save was not changed.
    pub fn put(&self, collection: &str, key: &str, object: Option<&StorageObject>) -> bool {
        let _lock = SAVE_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut doc) = self.read().filter(Value::is_object) else { return false };
        if !doc["storage"].is_object() {
            doc["storage"] = json!({});
        }
        if !doc["storage"][collection].is_object() {
            doc["storage"][collection] = json!({});
        }
        let Some(entries) = doc["storage"][collection].as_object_mut() else { return false };
        match object {
            Some(o) => {
                let user_id = entries.get(key).map(|e| e["user_id"].clone()).filter(Value::is_string);
                let entry = json!({
                    "value": o.value.to_string(),
                    "version": o.version,
                    "permission_read": if o.permission_read == Some(false) { 1 } else { 2 },
                    "permission_write": i32::from(o.permission_write != Some(false)),
                    "create_time": rfc3339(o.create_time),
                    "update_time": rfc3339(o.update_time),
                    "user_id": user_id.unwrap_or_else(|| json!(self.prefix.trim_end_matches('.'))),
                });
                entries.insert(key.to_string(), entry);
            }
            None => {
                if entries.remove(key).is_none() {
                    return false;
                }
            }
        }
        // whole file or nothing, so a crash cannot leave half a save
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, doc.to_string()).and_then(|()| std::fs::rename(&tmp, &self.path)).is_ok()
    }
}
