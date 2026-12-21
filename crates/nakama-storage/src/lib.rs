//! nakama-storage — storage for the Nakama Rust port.
//!
//! Mirrors Nakama's `core_storage.go` / `storage_index.go`: keyed object storage
//! (collection + key) with optimistic versioning. This is where the game's stash,
//! inventories, and profile live.
//!
//! The backend is a trait so the lite edition (embedded) and full edition (DB)
//! can both plug in; an in-memory backend is the working spine for now.

use std::collections::HashMap;
use std::sync::Mutex;

use nakama_protocol::StorageObject;

/// Low-level key/value backend (mirrors Nakama's db interface).
pub trait Backend: Send {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
    fn delete(&self, key: &str) -> bool;
    fn keys_with_prefix(&self, prefix: &str) -> Vec<String>;
}

/// In-memory backend (working spine). SQLite (lite) / DB (full) land with editions.
#[derive(Default)]
pub struct MemoryBackend {
    map: Mutex<HashMap<String, String>>,
}

impl Backend for MemoryBackend {
    fn get(&self, key: &str) -> Option<String> {
        self.map.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) {
        self.map.lock().unwrap().insert(key.to_string(), value.to_string());
    }
    fn delete(&self, key: &str) -> bool {
        self.map.lock().unwrap().remove(key).is_some()
    }
    fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        self.map
            .lock()
            .unwrap()
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect()
    }
}

/// Storage service: CRUD over StorageObject with version bump on write.
#[derive(Default)]
pub struct StorageService {
    backend: MemoryBackend,
}

fn object_key(user: &str, collection: &str, key: &str) -> String {
    format!("{}.{}.{}", user, collection, key)
}

fn collection_prefix(user: &str, collection: &str) -> String {
    format!("{}.{}.", user, collection)
}

impl StorageService {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read one object.
    pub fn read(&self, user: &str, collection: &str, key: &str) -> Option<StorageObject> {
        self.backend.get(&object_key(user, collection, key)).and_then(|s| {
            serde_json::from_str(&s).ok()
        })
    }

    /// Write (or create) an object, bumping its version. Returns the stored object.
    pub fn write(
        &self,
        user: &str,
        collection: &str,
        key: &str,
        value: serde_json::Value,
    ) -> StorageObject {
        let existing = self.read(user, collection, key);
        let version = match &existing {
            Some(prev) => {
                let n: u32 = prev.version.parse().unwrap_or(0);
                (n + 1).to_string()
            }
            None => "1".to_string(),
        };
        let obj = StorageObject {
            collection: collection.to_string(),
            key: key.to_string(),
            version,
            value,
            permission_read: Some(false),
            permission_write: Some(false),
        };
        if let Ok(s) = serde_json::to_string(&obj) {
            self.backend.set(&object_key(user, collection, key), &s);
        }
        obj
    }

    /// Delete one object.
    pub fn delete(&self, user: &str, collection: &str, key: &str) -> bool {
        self.backend.delete(&object_key(user, collection, key))
    }

    /// Admin listing across all users (console). Returns `(owner, object)` pairs
    /// whose full key starts with `prefix`. Owner is the part before the first dot.
    pub fn list_all(&self, prefix: &str) -> Vec<(String, StorageObject)> {
        self.backend
            .keys_with_prefix(prefix)
            .iter()
            .filter_map(|k| {
                let owner = k.split('.').next()?.to_string();
                let raw = self.backend.get(k)?;
                let obj = serde_json::from_str::<StorageObject>(&raw).ok()?;
                Some((owner, obj))
            })
            .collect()
    }

    /// List all objects in a user's collection.
    pub fn list(&self, user: &str, collection: &str) -> Vec<StorageObject> {
        self.backend
            .keys_with_prefix(&collection_prefix(user, collection))
            .iter()
            .filter_map(|k| self.backend.get(k))
            .filter_map(|s| serde_json::from_str::<StorageObject>(&s).ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_read_delete_round_trip() {
        let s = StorageService::new();
        let o = s.write("u1", "stash", "player", serde_json::json!({"slots": 10}));
        assert_eq!(o.version, "1");
        let back = s.read("u1", "stash", "player").unwrap();
        assert_eq!(back.value, serde_json::json!({"slots": 10}));
        assert!(s.delete("u1", "stash", "player"));
        assert!(s.read("u1", "stash", "player").is_none());
    }

    #[test]
    fn write_bumps_version() {
        let s = StorageService::new();
        s.write("u1", "inv", "a", serde_json::json!(1));
        let o2 = s.write("u1", "inv", "a", serde_json::json!(2));
        assert_eq!(o2.version, "2");
    }

    #[test]
    fn list_returns_collection() {
        let s = StorageService::new();
        s.write("u1", "stash", "a", serde_json::json!(1));
        s.write("u1", "stash", "b", serde_json::json!(2));
        s.write("u1", "other", "c", serde_json::json!(3));
        let items = s.list("u1", "stash");
        assert_eq!(items.len(), 2);
    }
}