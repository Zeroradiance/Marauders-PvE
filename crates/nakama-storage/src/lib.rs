//! nakama-storage — storage for the Nakama Rust port.
//!
//! Mirrors Nakama's `core_storage.go` / `storage_index.go`: keyed object storage
//! (collection + key) with optimistic versioning. This is where the game's stash,
//! inventories, and profile live.
//!
//! The backend is a trait so the lite edition (embedded) and full edition (DB)
//! can both plug in: `FileBackend` persists to a JSON document for the lite
//! edition, `SqlBackend` to a real database for the full edition, and
//! `MemoryBackend` is the in-memory spine (tests + last-resort fallback).

mod sql;

pub use sql::SqlBackend;

use std::collections::HashMap;
use std::sync::Mutex;

use nakama_protocol::StorageObject;

/// Low-level key/value backend (mirrors Nakama's db interface).
pub trait Backend: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
    fn delete(&self, key: &str) -> bool;
    fn keys_with_prefix(&self, prefix: &str) -> Vec<String>;
}

/// In-memory backend (working spine + tests).
#[derive(Default)]
pub struct MemoryBackend {
    map: Mutex<HashMap<String, String>>,
}

/// Embedded file backend for the lite edition: one JSON document of key→value
/// pairs on disk, loaded at boot and rewritten atomically on each mutation
/// (write-tmp + rename). Friend-scale servers mutate little enough that a
/// whole-document rewrite per write is simpler than a WAL and never corrupts
/// the file on crash.
pub struct FileBackend {
    map: Mutex<HashMap<String, String>>,
    path: std::path::PathBuf,
}

impl FileBackend {
    /// Load the document at `path` (creating parent dirs; missing file = empty).
    pub fn open(path: impl Into<std::path::PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let map = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<HashMap<String, String>>(&text).unwrap_or_default(),
            Err(_) => HashMap::new(),
        };
        Ok(Self { map: Mutex::new(map), path })
    }

    fn persist(&self, map: &HashMap<String, String>) {
        let tmp = self.path.with_extension("json.tmp");
        if let Ok(text) = serde_json::to_string(map) {
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
    }
}

impl Backend for FileBackend {
    fn get(&self, key: &str) -> Option<String> {
        self.map.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) {
        let mut map = self.map.lock().unwrap();
        map.insert(key.to_string(), value.to_string());
        self.persist(&map);
    }
    fn delete(&self, key: &str) -> bool {
        let mut map = self.map.lock().unwrap();
        let removed = map.remove(key).is_some();
        if removed {
            self.persist(&map);
        }
        removed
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
pub struct StorageService {
    backend: Box<dyn Backend>,
}

impl Default for StorageService {
    fn default() -> Self {
        Self { backend: Box::new(MemoryBackend::default()) }
    }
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

    /// Embedded (lite) edition: storage that persists to a file on disk and
    /// reloads it at boot.
    pub fn open(path: impl Into<std::path::PathBuf>) -> std::io::Result<Self> {
        Ok(Self { backend: Box::new(FileBackend::open(path)?) })
    }

    /// Full edition (or tests): bring your own backend, e.g.
    /// `SqlBackend::connect(dsn)`.
    pub fn with_backend(backend: Box<dyn Backend>) -> Self {
        Self { backend }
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
    fn file_backend_persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!("nakama-storage-test-{}", std::process::id()));
        let path = dir.join("storage.json");
        let _ = std::fs::remove_dir_all(&dir);

        {
            let s = StorageService::open(&path).unwrap();
            s.write("u1", "stash", "player", serde_json::json!({"slots": 10}));
            s.write("u1", "inv", "a", serde_json::json!(1));
        }
        // reopen: everything survived
        let s = StorageService::open(&path).unwrap();
        let back = s.read("u1", "stash", "player").unwrap();
        assert_eq!(back.value, serde_json::json!({"slots": 10}));
        assert_eq!(s.list("u1", "stash").len(), 1);
        // delete persists too
        assert!(s.delete("u1", "stash", "player"));
        drop(s);
        let s = StorageService::open(&path).unwrap();
        assert!(s.read("u1", "stash", "player").is_none());
        let _ = std::fs::remove_dir_all(&dir);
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