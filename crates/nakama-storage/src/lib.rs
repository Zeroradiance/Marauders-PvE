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

mod save;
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
    /// Reads and writes that failed so far (the calls above can't say). A backend that can't fail stays at 0.
    fn errors(&self) -> u64 {
        0
    }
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
    save: Mutex<Option<save::Save>>,
}

impl Default for StorageService {
    fn default() -> Self {
        Self { backend: Box::new(MemoryBackend::default()), save: Mutex::default() }
    }
}

fn object_key(user: &str, collection: &str, key: &str) -> String {
    format!("{}.{}.{}", user, collection, key)
}

fn collection_prefix(user: &str, collection: &str) -> String {
    format!("{}.{}.", user, collection)
}

fn md5_hex(bytes: &[u8]) -> String {
    use md5::Digest;
    md5::Md5::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn ack_of(obj: &StorageObject, user_id: &str) -> StorageAck {
    StorageAck {
        collection: obj.collection.clone(),
        key: obj.key.clone(),
        user_id: user_id.to_string(),
        version: obj.version.clone(),
        create_time: obj.create_time,
        update_time: obj.update_time,
    }
}

/// One storage write op (mirrors core_storage.go's `StorageOpWrite`).
#[derive(Debug)]
pub struct StorageOpWrite {
    pub owner_id: String,
    pub collection: String,
    pub key: String,
    pub value: serde_json::Value,
    /// Expected version: `""` = last-write-wins upsert, `"*"` = insert-only
    /// (OCC if-not-exists), anything else = exact version to match (OCC
    /// if-match) — the three cases of the oracle's `storagePrepBatch`.
    pub version: String,
    pub permission_read: Option<bool>,
    pub permission_write: Option<bool>,
}

impl StorageOpWrite {
    /// Desired read permission after the op (the oracle defaults to 1, public).
    pub fn permission_read(&self) -> bool {
        self.permission_read.unwrap_or(true)
    }
    /// Desired write permission after the op (the oracle defaults to 1, public).
    pub fn permission_write(&self) -> bool {
        self.permission_write.unwrap_or(true)
    }
    /// The version a successful write stores: md5 of the value text, as the
    /// oracle's `expectedVersion()`.
    pub fn expected_version(&self) -> String {
        md5_hex(self.value.to_string().as_bytes())
    }
}

/// One storage delete op (mirrors the oracle's `StorageOpDelete`).
#[derive(Debug)]
pub struct StorageOpDelete {
    pub owner_id: String,
    pub collection: String,
    pub key: String,
    /// Exact version to delete at; `""` skips the OCC check.
    pub version: String,
}

/// The ack a successful write returns (mirrors `api.StorageObjectAck`).
#[derive(Debug, Clone)]
pub struct StorageAck {
    pub collection: String,
    pub key: String,
    pub user_id: String,
    pub version: String,
    pub create_time: u64,
    pub update_time: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StorageWriteError {
    /// OCC version mismatch, insert-only against an existing row, or OCC
    /// against a missing row (the oracle's unique-violation / NoRows paths).
    VersionRejected,
    /// Non-authoritative write to a row whose write permission is owner-only.
    PermissionRejected,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StorageDeleteError {
    /// Not found, version check failed, or permission denied — the oracle's
    /// single InvalidArgument delete rejection.
    Rejected,
}

impl StorageService {
    pub fn new() -> Self {
        Self::default()
    }

    /// Embedded (lite) edition: storage that persists to a file on disk and
    /// reloads it at boot.
    pub fn open(path: impl Into<std::path::PathBuf>) -> std::io::Result<Self> {
        Ok(Self { backend: Box::new(FileBackend::open(path)?), save: Mutex::default() })
    }

    /// Full edition (or tests): bring your own backend, e.g.
    /// `SqlBackend::connect(dsn)`.
    pub fn with_backend(backend: Box<dyn Backend>) -> Self {
        Self { backend, save: Mutex::default() }
    }

    /// `user`'s objects are the save file at `path` from now on: read for every look, so another save
    /// copied over it shows at once, and written back after a change.
    pub fn bind_save(&self, user: &str, path: &std::path::Path) {
        *self.save.lock().unwrap() = Some(save::Save::new(user, path));
    }

    /// Runs `f` on the save when `object_key` belongs in it.
    fn in_save<T>(&self, object_key: &str, f: impl FnOnce(&save::Save, &str, &str) -> T) -> Option<T> {
        let save = self.save.lock().unwrap();
        let save = save.as_ref()?;
        let (collection, key) = save.owns(object_key)?;
        Some(f(save, collection, key))
    }

    fn get_raw(&self, object_key: &str) -> Option<String> {
        self.in_save(object_key, |s, c, k| s.get(c, k)).unwrap_or_else(|| self.backend.get(object_key))
    }

    fn set_raw(&self, object_key: &str, value: &str) {
        let saved = self.in_save(object_key, |s, c, k| {
            if !serde_json::from_str(value).is_ok_and(|o| s.put(c, k, Some(&o))) {
                eprintln!("nakama-storage: cannot write {c}/{k} to the save");
            }
        });
        if saved.is_none() {
            self.backend.set(object_key, value);
        }
    }

    fn delete_raw(&self, object_key: &str) -> bool {
        self.in_save(object_key, |s, c, k| s.put(c, k, None)).unwrap_or_else(|| self.backend.delete(object_key))
    }

    fn keys_raw(&self, prefix: &str) -> Vec<String> {
        let mut keys = self.backend.keys_with_prefix(prefix);
        if let Some(save) = self.save.lock().unwrap().as_ref() {
            keys.retain(|k| save.owns(k).is_none());
            keys.extend(save.keys(prefix));
        }
        keys
    }

    /// See [`Backend::errors`]: a caller that must know compares this before and after.
    pub fn errors(&self) -> u64 {
        self.backend.errors()
    }

    /// Read one object.
    pub fn read(&self, user: &str, collection: &str, key: &str) -> Option<StorageObject> {
        self.get_raw(&object_key(user, collection, key)).and_then(|s| {
            serde_json::from_str(&s).ok()
        })
    }

    /// Write (or create) an object, last-write-wins, as an authoritative
    /// server-side write. Returns the stored object.
    pub fn write(
        &self,
        user: &str,
        collection: &str,
        key: &str,
        value: serde_json::Value,
    ) -> StorageObject {
        let op = StorageOpWrite {
            owner_id: user.to_string(),
            collection: collection.to_string(),
            key: key.to_string(),
            value,
            version: String::new(),
            permission_read: None,
            permission_write: None,
        };
        // An authoritative last-write-wins upsert can never be rejected.
        self.write_objects(&[op], true)
            .expect("authoritative LWW write cannot reject");
        self.read(user, collection, key).expect("object just written")
    }

    /// Delete one object, as an authoritative delete without OCC: a missing
    /// row is a no-op, as the oracle's authoritative path treats it.
    pub fn delete(&self, user: &str, collection: &str, key: &str) -> bool {
        self.delete_raw(&object_key(user, collection, key))
    }

    /// The oracle's `storageWriteObjects`: batch writes in a deadlock-free
    /// order (collection, key, owner; ties in input order, so the last write
    /// to the same object is the one stored), with the oracle's three version
    /// cases and permission checks. Authoritative = server-side (runtime /
    /// module) writes, which bypass the write-permission check.
    pub fn write_objects(
        &self,
        ops: &[StorageOpWrite],
        authoritative: bool,
    ) -> Result<Vec<StorageAck>, StorageWriteError> {
        let mut order: Vec<usize> = (0..ops.len()).collect();
        order.sort_by(|&a, &b| {
            (
                ops[a].collection.as_str(),
                ops[a].key.as_str(),
                ops[a].owner_id.as_str(),
            )
                .cmp(&(
                    ops[b].collection.as_str(),
                    ops[b].key.as_str(),
                    ops[b].owner_id.as_str(),
                ))
                .then_with(|| a.cmp(&b))
        });
        let mut acks: Vec<Option<StorageAck>> = vec![None; ops.len()];
        let now = now_millis();
        for &i in &order {
            let op = &ops[i];
            let object_key = object_key(&op.owner_id, &op.collection, &op.key);
            let existing: Option<StorageObject> =
                self.get_raw(&object_key).and_then(|s| serde_json::from_str(&s).ok());
            let ack = match existing {
                None => {
                    if op.version.is_empty() || op.version == "*" {
                        let obj = StorageObject {
                            collection: op.collection.clone(),
                            key: op.key.clone(),
                            version: op.expected_version(),
                            value: op.value.clone(),
                            permission_read: Some(op.permission_read()),
                            permission_write: Some(op.permission_write()),
                            create_time: now,
                            update_time: now,
                        };
                        if let Ok(s) = serde_json::to_string(&obj) {
                            self.set_raw(&object_key, &s);
                        }
                        Some(ack_of(&obj, &op.owner_id))
                    } else {
                        // OCC if-match against a missing row: the oracle's
                        // NoRows path, always a version rejection.
                        return Err(StorageWriteError::VersionRejected);
                    }
                }
                Some(prev) => {
                    if op.version == "*" {
                        // Insert-only against an existing row: the oracle's
                        // unique-violation path.
                        return Err(StorageWriteError::VersionRejected);
                    }
                    let prev_read = prev.permission_read.unwrap_or(false);
                    let prev_write = prev.permission_write.unwrap_or(false);
                    if op.version.is_empty() {
                        // Last-write-wins upsert.
                        if !authoritative && !prev_write {
                            return Err(StorageWriteError::PermissionRejected);
                        }
                        if prev.version == op.expected_version()
                            && prev_read == op.permission_read()
                            && prev_write == op.permission_write()
                        {
                            // The oracle's micro-optimization: identical
                            // content and permissions leave the row (and its
                            // update_time) untouched.
                            Some(ack_of(&prev, &op.owner_id))
                        } else {
                            Some(self.put(&object_key, &prev, op, now))
                        }
                    } else if prev.version != op.version {
                        // OCC if-match, disambiguated like the oracle:
                        // permission first, then version.
                        if !authoritative && !prev_write {
                            return Err(StorageWriteError::PermissionRejected);
                        }
                        return Err(StorageWriteError::VersionRejected);
                    } else {
                        if !authoritative && !prev_write {
                            return Err(StorageWriteError::PermissionRejected);
                        }
                        Some(self.put(&object_key, &prev, op, now))
                    }
                }
            };
            acks[i] = ack;
        }
        Ok(acks
            .into_iter()
            .map(|a| a.expect("every op gets an ack or an early return"))
            .collect())
    }

    fn put(
        &self,
        object_key: &str,
        prev: &StorageObject,
        op: &StorageOpWrite,
        now: u64,
    ) -> StorageAck {
        let mut obj = prev.clone();
        obj.value = op.value.clone();
        obj.version = op.expected_version();
        obj.permission_read = Some(op.permission_read());
        obj.permission_write = Some(op.permission_write());
        obj.update_time = now;
        if let Ok(s) = serde_json::to_string(&obj) {
            self.set_raw(object_key, &s);
        }
        ack_of(&obj, &op.owner_id)
    }

    /// The oracle's `storageDeleteObjects`: sorted (collection, key, owner),
    /// optional exact-version condition, write-permission check for
    /// non-authoritative deletes. A missing row is a rejection, except an
    /// authoritative delete without OCC (a safe no-op, as the oracle says).
    pub fn delete_objects(
        &self,
        ops: &[StorageOpDelete],
        authoritative: bool,
    ) -> Result<(), StorageDeleteError> {
        let mut order: Vec<usize> = (0..ops.len()).collect();
        order.sort_by(|&a, &b| {
            (
                ops[a].collection.as_str(),
                ops[a].key.as_str(),
                ops[a].owner_id.as_str(),
            )
                .cmp(&(
                    ops[b].collection.as_str(),
                    ops[b].key.as_str(),
                    ops[b].owner_id.as_str(),
                ))
                .then_with(|| a.cmp(&b))
        });
        for &i in &order {
            let op = &ops[i];
            let object_key = object_key(&op.owner_id, &op.collection, &op.key);
            let existing: Option<StorageObject> =
                self.get_raw(&object_key).and_then(|s| serde_json::from_str(&s).ok());
            if let Some(obj) = &existing {
                if !op.version.is_empty() && obj.version != op.version {
                    return Err(StorageDeleteError::Rejected);
                }
                if !authoritative && !obj.permission_write.unwrap_or(false) {
                    return Err(StorageDeleteError::Rejected);
                }
            }
            let removed = self.delete_raw(&object_key);
            if !removed && !(authoritative && op.version.is_empty()) {
                return Err(StorageDeleteError::Rejected);
            }
        }
        Ok(())
    }

    /// Restore a row verbatim (no version bump, no permission defaults): used
    /// by the multi-update batch's rollback path.
    pub fn restore_object(&self, user: &str, obj: &StorageObject) {
        if let Ok(s) = serde_json::to_string(obj) {
            self.set_raw(&object_key(user, &obj.collection, &obj.key), &s);
        }
    }

    /// Admin listing across all users (console). Returns `(owner, object)` pairs
    /// whose full key starts with `prefix`. Owner is the part before the first dot.
    pub fn list_all(&self, prefix: &str) -> Vec<(String, StorageObject)> {
        self.keys_raw(prefix)
            .iter()
            .filter_map(|k| {
                let owner = k.split('.').next()?.to_string();
                let raw = self.get_raw(k)?;
                let obj = serde_json::from_str::<StorageObject>(&raw).ok()?;
                Some((owner, obj))
            })
            .collect()
    }

    /// List all objects in a user's collection.
    pub fn list(&self, user: &str, collection: &str) -> Vec<StorageObject> {
        self.keys_raw(&collection_prefix(user, collection))
            .iter()
            .filter_map(|k| self.get_raw(k))
            .filter_map(|s| serde_json::from_str::<StorageObject>(&s).ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_bound_save_is_the_players_store() {
        use serde_json::json;
        let file = std::env::temp_dir().join(format!("nakama-save-{}.json", std::process::id()));
        let cash = |amount: &str| {
            json!({"user": {"id": "keep"}, "storage": {
                "public": {"titleNews": {"value": "{}"}},
                "playerstats": {"cash": {"value": format!("{{\r\n\t\"value\": \"{amount}\"\r\n}}"),
                    "permission_read": 1, "permission_write": 1, "version": "v1",
                    "create_time": "2026-12-02T18:51:28Z", "update_time": "2026-12-02T18:51:28Z"}}}})
            .to_string()
        };
        std::fs::write(&file, cash("52743")).unwrap();
        let store = super::StorageService::new();
        store.bind_save("steam-1", &file);
        let read = store.read("steam-1", "playerstats", "cash").expect("from the save");
        assert_eq!((read.value["value"].as_str(), read.permission_read), (Some("52743"), Some(false)));
        assert_eq!(nakama_protocol::rfc3339(read.create_time), "2026-12-02T18:51:28Z");
        assert_eq!(store.list("steam-1", "public").len(), 1, "the title's news comes from the save too");

        store.write("steam-1", "inventory", "7", json!({"equip": true}));
        store.write("steam-2", "inventory", "8", json!({"equip": false}));
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["storage"]["inventory"]["7"]["value"], "{\"equip\":true}");
        assert!(doc["storage"]["inventory"].get("8").is_none(), "another player stays out of the save");
        assert_eq!((doc["user"]["id"].as_str(), doc["storage"]["public"]["titleNews"].is_object()), (Some("keep"), true));
        assert!(store.delete("steam-1", "inventory", "7"));
        assert_eq!(store.list("steam-1", "inventory").len(), 0);
        assert_eq!(store.list("steam-2", "inventory").len(), 1);

        // An older copy of the same object in the server's own store (from before the save was bound)
        // must not stand in for the save: the game writes back what it extracted with, unchanged.
        let value = json!({"equip": true});
        let store2 = super::StorageService::new();
        store2.write("steam-1", "inventory", "9", value.clone());
        store2.bind_save("steam-1", &file);
        let op = super::StorageOpWrite {
            owner_id: "steam-1".into(), collection: "inventory".into(), key: "9".into(), value,
            version: String::new(), permission_read: None, permission_write: None,
        };
        store2.write_objects(&[op], false).unwrap();
        assert!(store2.read("steam-1", "inventory", "9").is_some(), "written to the save");

        // the launcher copies another save over it
        std::fs::write(&file, cash("10")).unwrap();
        assert_eq!(store.read("steam-1", "playerstats", "cash").unwrap().value["value"], "10");
        std::fs::remove_file(&file).unwrap();
    }

    use super::*;

    fn op(
        owner: &str,
        collection: &str,
        key: &str,
        value: serde_json::Value,
        version: &str,
    ) -> StorageOpWrite {
        StorageOpWrite {
            owner_id: owner.to_string(),
            collection: collection.to_string(),
            key: key.to_string(),
            value,
            version: version.to_string(),
            permission_read: None,
            permission_write: None,
        }
    }

    #[test]
    fn write_read_delete_round_trip() {
        let s = StorageService::new();
        let v = serde_json::json!({"slots": 10});
        let o = s.write("u1", "stash", "player", v.clone());
        // The oracle's version: md5 of the value text.
        assert_eq!(o.version, md5_hex(v.to_string().as_bytes()));
        let back = s.read("u1", "stash", "player").unwrap();
        assert_eq!(back.value, v);
        assert!(s.delete("u1", "stash", "player"));
        assert!(s.read("u1", "stash", "player").is_none());
    }

    #[test]
    fn lww_upsert_stores_md5_version() {
        let s = StorageService::new();
        s.write("u1", "inv", "a", serde_json::json!(1));
        let v2 = serde_json::json!(2);
        let o2 = s.write("u1", "inv", "a", v2.clone());
        assert_eq!(o2.version, md5_hex(v2.to_string().as_bytes()));
        assert_ne!(o2.version, "1");
    }

    #[test]
    fn identical_content_write_keeps_update_time() {
        let s = StorageService::new();
        let v = serde_json::json!({"n": 1});
        s.write("u1", "c", "k", v.clone());
        let first = s.read("u1", "c", "k").unwrap();
        // Past the clock's millisecond resolution, so a touched row would
        // show a new update_time.
        std::thread::sleep(std::time::Duration::from_millis(2));
        // Same value text: the oracle's micro-optimization leaves the row
        // (and update_time) untouched.
        s.write_objects(&[op("u1", "c", "k", v.clone(), "")], true)
            .unwrap();
        let back = s.read("u1", "c", "k").unwrap();
        assert_eq!(back.update_time, first.update_time);
        // Different content does move it.
        s.write_objects(&[op("u1", "c", "k", serde_json::json!({"n": 2}), "")], true)
            .unwrap();
        let back = s.read("u1", "c", "k").unwrap();
        assert!(back.update_time > first.update_time);
    }

    #[test]
    fn occ_if_match_updates_only_on_version_hit() {
        let s = StorageService::new();
        let v1 = serde_json::json!(1);
        s.write("u1", "c", "k", v1.clone());
        let v1_md5 = md5_hex(v1.to_string().as_bytes());
        // A stale expected version is rejected, row untouched.
        let stale = md5_hex(serde_json::json!(999).to_string().as_bytes());
        assert_eq!(
            s.write_objects(&[op("u1", "c", "k", serde_json::json!(2), &stale)], true)
                .unwrap_err(),
            StorageWriteError::VersionRejected
        );
        // The matching version goes through and stores the new md5.
        let v2 = serde_json::json!(2);
        let acks = s
            .write_objects(&[op("u1", "c", "k", v2.clone(), &v1_md5)], true)
            .unwrap();
        assert_eq!(acks[0].version, md5_hex(v2.to_string().as_bytes()));
    }

    #[test]
    fn occ_against_missing_row_rejects() {
        let s = StorageService::new();
        assert_eq!(
            s.write_objects(&[op("u1", "c", "k", serde_json::json!(1), "deadbeef")], true)
                .unwrap_err(),
            StorageWriteError::VersionRejected
        );
        assert!(s.read("u1", "c", "k").is_none());
    }

    #[test]
    fn star_insert_only_rejects_existing() {
        let s = StorageService::new();
        s.write("u1", "c", "k", serde_json::json!(1));
        assert_eq!(
            s.write_objects(&[op("u1", "c", "k", serde_json::json!(2), "*")], true)
                .unwrap_err(),
            StorageWriteError::VersionRejected
        );
        // Against a missing row, "*" inserts.
        s.write_objects(&[op("u1", "c", "other", serde_json::json!(2), "*")], true)
            .unwrap();
        assert_eq!(s.read("u1", "c", "other").unwrap().value, serde_json::json!(2));
    }

    #[test]
    fn permissions_default_public_and_non_authoritative_checks() {
        let s = StorageService::new();
        // Default permissions are the oracle's 1/1 (public).
        s.write("u1", "c", "pub", serde_json::json!(1));
        let o = s.read("u1", "c", "pub").unwrap();
        assert_eq!(o.permission_read, Some(true));
        assert_eq!(o.permission_write, Some(true));
        // An owner-only row rejects a non-authoritative write...
        s.write_objects(
            &[StorageOpWrite {
                owner_id: "u1".into(),
                collection: "c".into(),
                key: "priv".into(),
                value: serde_json::json!(1),
                version: String::new(),
                permission_read: Some(false),
                permission_write: Some(false),
            }],
            true,
        )
        .unwrap();
        assert_eq!(
            s.write_objects(&[op("u1", "c", "priv", serde_json::json!(2), "")], false)
                .unwrap_err(),
            StorageWriteError::PermissionRejected
        );
        // ...but an authoritative write bypasses the check.
        s.write_objects(&[op("u1", "c", "priv", serde_json::json!(2), "")], true)
            .unwrap();
        assert_eq!(s.read("u1", "c", "priv").unwrap().value, serde_json::json!(2));
    }

    #[test]
    fn same_object_batch_last_write_wins_in_input_order() {
        let s = StorageService::new();
        let a = op("u1", "c", "k", serde_json::json!("a"), "");
        let b = op("u1", "c", "k", serde_json::json!("b"), "");
        s.write_objects(&[a, b], true).unwrap();
        assert_eq!(s.read("u1", "c", "k").unwrap().value, serde_json::json!("b"));
    }

    #[test]
    fn delete_objects_version_and_permission_checks() {
        let s = StorageService::new();
        let v = serde_json::json!(1);
        s.write("u1", "c", "k", v.clone());
        let good = md5_hex(v.to_string().as_bytes());
        // Version mismatch rejects.
        assert_eq!(
            s.delete_objects(
                &[StorageOpDelete {
                    owner_id: "u1".into(),
                    collection: "c".into(),
                    key: "k".into(),
                    version: "stale".into(),
                }],
                true
            )
            .unwrap_err(),
            StorageDeleteError::Rejected
        );
        // Matching version deletes.
        s.delete_objects(
            &[StorageOpDelete {
                owner_id: "u1".into(),
                collection: "c".into(),
                key: "k".into(),
                version: good,
            }],
            true,
        )
        .unwrap();
        assert!(s.read("u1", "c", "k").is_none());
        // Non-authoritative delete of a missing row rejects.
        assert_eq!(
            s.delete_objects(
                &[StorageOpDelete {
                    owner_id: "u1".into(),
                    collection: "c".into(),
                    key: "gone".into(),
                    version: String::new(),
                }],
                false
            )
            .unwrap_err(),
            StorageDeleteError::Rejected
        );
        // Authoritative delete of a missing row is a no-op, not an error.
        s.delete_objects(
            &[StorageOpDelete {
                owner_id: "u1".into(),
                collection: "c".into(),
                key: "gone".into(),
                version: String::new(),
            }],
            true,
        )
        .unwrap();
    }

    #[test]
    fn non_authoritative_delete_rejects_owner_only_row() {
        let s = StorageService::new();
        s.write_objects(
            &[StorageOpWrite {
                owner_id: "u1".into(),
                collection: "c".into(),
                key: "priv".into(),
                value: serde_json::json!(1),
                version: String::new(),
                permission_read: Some(false),
                permission_write: Some(false),
            }],
            true,
        )
        .unwrap();
        assert_eq!(
            s.delete_objects(
                &[StorageOpDelete {
                    owner_id: "u1".into(),
                    collection: "c".into(),
                    key: "priv".into(),
                    version: String::new(),
                }],
                false
            )
            .unwrap_err(),
            StorageDeleteError::Rejected
        );
        assert!(s.read("u1", "c", "priv").is_some());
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