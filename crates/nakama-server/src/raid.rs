//! What the live raid server did with the stash (upstream `backend/nakama_standin.py`, `watch_checkout`).
//! The mod hands the worn gear in `loadout.json` to the game at raid start and lists the ids it loaded in
//! `checkout.txt`: they leave the stash, so a death loses them. An extraction saves what came out as new items.
//! A raid that ended neither way (quit, crash) gives them back at the next login or raid.
//!
//! Not ported from upstream: gifts, stolen ships and found items.

use std::path::{Path, PathBuf};
use std::time::Duration;

use nakama_protocol::SAVE_FILE;
use serde_json::{json, Map, Value};

/// The save in play and the signal files beside it.
pub struct Raid {
    save: PathBuf,
}

impl Raid {
    pub fn new(save: &Path) -> Raid {
        Raid { save: save.to_path_buf() }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.save.with_file_name(name)
    }

    /// One look at the mod's files; also keeps `loadout.json` and `cosmetics.json` current.
    pub fn tick(&self) {
        let lost = self.take("ship_lost.txt").is_some();
        let gate = self.take("ship_gate.txt");
        let keep = self.take("ship_keep.txt").is_some();
        if lost || gate.is_some() || keep {
            let in_gate = gate.as_deref() == Some("1");
            self.change(|doc| ended(doc, lost || in_gate || keep, keep));
        }
        if let Some(ids) = self.take("checkout.txt") {
            self.back_up();
            let ids: Vec<&str> = ids.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            self.change(|doc| {
                give_back(doc);
                take_out(doc, &ids);
            });
        }
        if let Some(doc) = self.read() {
            write_if_changed(&self.file("loadout.json"), &loadout(&doc));
            write_if_changed(&self.file("cosmetics.json"), &cosmetics(&doc));
        }
    }

    /// The server started or you logged in: a raid still open ended without an extraction or death.
    pub fn give_back(&self) {
        self.change(give_back);
    }

    /// The file's text, once.
    fn take(&self, name: &str) -> Option<String> {
        let path = self.file(name);
        let text = std::fs::read_to_string(&path).ok()?;
        std::fs::remove_file(path).ok()?;
        Some(text.trim().to_string())
    }

    fn read(&self) -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(&self.save).ok()?).ok()
    }

    /// Rewrites the save when `edit` changed it.
    fn change(&self, edit: impl FnOnce(&mut Value)) {
        let _lock = SAVE_FILE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(before) = self.read().filter(Value::is_object) else { return };
        let mut doc = before.clone();
        edit(&mut doc);
        if doc == before {
            return;
        }
        // whole file or nothing, so a crash cannot leave half a save
        let tmp = self.save.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, doc.to_string()).and_then(|()| std::fs::rename(&tmp, &self.save)) {
            eprintln!("raid: cannot write {}: {e}", self.save.display());
        }
    }

    /// The launcher's "Undo last raid" copies.
    fn back_up(&self) {
        let _ = std::fs::copy(&self.save, self.file("state.before-last-raid.json"));
        let undo_crew = self.file("crew.before-last-raid.lua");
        if std::fs::copy(self.file("crew.lua"), &undo_crew).is_err() {
            let _ = std::fs::remove_file(undo_crew);
        }
    }
}

/// Looks every second for as long as the server runs.
pub fn spawn(raid: Raid) {
    std::thread::Builder::new()
        .name("raid".into())
        .spawn(move || {
            raid.give_back();
            loop {
                raid.tick();
                std::thread::sleep(Duration::from_secs(1));
            }
        })
        .expect("spawn raid thread");
}

/// The host's game logging in, not a friend joining the host's server: only that ends an open raid.
pub fn is_host_login(path: &str, query: &str, host: &str) -> bool {
    let host_user = format!("username={host}");
    !host.is_empty() && path.starts_with("/v2/account/authenticate/") && query.split('&').any(|q| q == host_user)
}

fn is_ship(item: &Value) -> bool {
    item["value"].as_str().is_some_and(|v| v.contains("_Ship-"))
}

/// Moves the ids from the stash into the open raid.
fn take_out(doc: &mut Value, ids: &[&str]) {
    let Some(inventory) = doc["storage"]["inventory"].as_object_mut() else { return };
    let taken: Map<String, Value> =
        ids.iter().filter_map(|id| Some((id.to_string(), inventory.remove(*id)?))).collect();
    if !taken.is_empty() {
        doc["raid_out"] = json!({"items": taken, "ended": false});
    }
}

/// The mod's word on how the raid is going; `ship_home` is F9 Extract now, which saves no ship item.
fn ended(doc: &mut Value, ended: bool, ship_home: bool) {
    if !doc["raid_out"].is_object() {
        return;
    }
    doc["raid_out"]["ended"] = ended.into();
    if !ship_home {
        return;
    }
    let ships: Vec<(String, Value)> = doc["raid_out"]["items"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, item)| is_ship(item))
        .map(|(key, item)| (key.clone(), item.clone()))
        .collect();
    if let Some(inventory) = doc["storage"]["inventory"].as_object_mut() {
        inventory.extend(ships);
    }
}

/// Closes the open raid: what went in goes back unless it ended by extraction or death.
fn give_back(doc: &mut Value) {
    let Some(out) = doc.as_object_mut().and_then(|d| d.remove("raid_out")) else { return };
    if out["ended"] == true {
        return;
    }
    let Some(items) = out["items"].as_object() else { return };
    if !doc["storage"]["inventory"].is_object() {
        doc["storage"]["inventory"] = json!({});
    }
    if let Some(inventory) = doc["storage"]["inventory"].as_object_mut() {
        for (key, item) in items {
            inventory.entry(key.clone()).or_insert_with(|| item.clone());
        }
    }
}

/// A stored value, which the save keeps as JSON text.
fn stored(object: &Value) -> Option<Value> {
    serde_json::from_str(object["value"].as_str()?).ok()
}

/// The worn items, as `Server_AwsN_EquippedItemsReturned` takes them. Only one ship: the one set active last.
fn loadout(doc: &Value) -> String {
    let mut items = Vec::new();
    let mut ship: Option<((&str, &str, &String), Value)> = None;
    for (key, object) in doc["storage"]["inventory"].as_object().into_iter().flatten() {
        let Some(value) = stored(object).filter(|v| v["equip"] == true) else { continue };
        if is_ship(&value) {
            let time = |name: &str| object[name].as_str().unwrap_or("");
            let age = (time("update_time"), time("create_time"), key);
            if ship.as_ref().is_none_or(|(newest, _)| age > *newest) {
                ship = Some((age, value));
            }
        } else {
            items.push(json!({ "value": value }));
        }
    }
    items.extend(ship.map(|(_, value)| json!({ "value": value })));
    Value::from(items).to_string()
}

/// Head, body and voice, as `Server_AwsN_EquippedplayerCosmeticsReturned` takes them: rows, unwrapped.
fn cosmetics(doc: &Value) -> String {
    let rows: Vec<Value> = doc["storage"]["cosequipped"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, object)| {
            let row = match stored(object)?.get("value")? {
                Value::String(text) if !text.is_empty() => text.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            Some(json!({"key": key, "value": row}))
        })
        .collect();
    Value::from(rows).to_string()
}

fn write_if_changed(path: &Path, text: &str) {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return;
    }
    let tmp = path.with_extension("tmp");
    if let Err(e) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)) {
        eprintln!("raid: cannot write {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(value: &str, equip: bool) -> Value {
        json!({"value": json!({"value": value, "equip": equip}).to_string(), "update_time": "2026-01-01T00:00:00Z"})
    }

    /// A save folder of its own with a knife and vest worn and a spare.
    fn save(name: &str) -> Raid {
        let dir = std::env::temp_dir().join(format!("raid-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let doc = json!({"user": {"id": "u"}, "storage": {
            "inventory": {
                "1": item("1-Knife-1", true), "2": item("2-Vest-1", true), "3": item("3-Ammo-60", false),
                "4": item("4-Old_Ship-1", true),
                "5": {"value": json!({"value": "5-New_Ship-1", "equip": true}).to_string(),
                      "update_time": "2026-02-01T00:00:00Z"},
            },
            "cosequipped": {"head": {"value": "{\r\n\t\"value\": \"6\"\r\n}"}},
        }});
        let raid = Raid::new(&dir.join("state.json"));
        std::fs::write(&raid.save, doc.to_string()).unwrap();
        raid
    }

    fn stash(raid: &Raid) -> Vec<String> {
        raid.read().unwrap()["storage"]["inventory"].as_object().unwrap().keys().cloned().collect()
    }

    fn signal(raid: &Raid, name: &str, text: &str) {
        std::fs::write(raid.file(name), text).unwrap();
        raid.tick();
    }

    #[test]
    fn the_mod_gets_the_worn_items_one_ship_and_the_look() {
        let raid = save("loadout");
        raid.tick();
        let text = |name| std::fs::read_to_string(raid.file(name)).unwrap();
        let worn: Vec<Value> = serde_json::from_str(&text("loadout.json")).unwrap();
        let rows: Vec<&str> = worn.iter().map(|i| i["value"]["value"].as_str().unwrap()).collect();
        assert_eq!(rows, ["1-Knife-1", "2-Vest-1", "5-New_Ship-1"]);
        assert_eq!(text("cosmetics.json"), r#"[{"key":"head","value":"6"}]"#);
    }

    #[test]
    fn what_goes_into_a_raid_leaves_the_stash_and_a_death_loses_it() {
        let raid = save("death");
        signal(&raid, "checkout.txt", "1\n2\n");
        assert_eq!(stash(&raid), ["3", "4", "5"]);
        assert!(!raid.file("checkout.txt").exists());
        assert!(raid.file("state.before-last-raid.json").exists());
        signal(&raid, "ship_lost.txt", "");
        raid.give_back();
        assert_eq!(stash(&raid), ["3", "4", "5"]);
        assert!(raid.read().unwrap()["raid_out"].is_null());
    }

    #[test]
    fn a_raid_that_just_stops_gives_the_gear_back() {
        let raid = save("quit");
        signal(&raid, "checkout.txt", "1\n");
        raid.give_back();
        assert_eq!(stash(&raid), ["1", "2", "3", "4", "5"]);
    }

    #[test]
    fn a_new_raid_first_closes_the_old_one() {
        let raid = save("again");
        signal(&raid, "checkout.txt", "1\n");
        signal(&raid, "checkout.txt", "2\n");
        assert_eq!(stash(&raid), ["1", "3", "4", "5"]);
    }

    #[test]
    fn backing_out_of_a_gate_leaves_the_raid_open() {
        let raid = save("gate");
        signal(&raid, "checkout.txt", "1\n");
        signal(&raid, "ship_gate.txt", "1");
        signal(&raid, "ship_gate.txt", "0");
        raid.give_back();
        assert_eq!(stash(&raid), ["1", "2", "3", "4", "5"]);
    }

    #[test]
    fn extract_now_brings_the_ship_home() {
        let raid = save("keep");
        signal(&raid, "checkout.txt", "1\n5\n");
        signal(&raid, "ship_keep.txt", "1");
        raid.give_back();
        assert_eq!(stash(&raid), ["2", "3", "4", "5"]);
    }

    #[test]
    fn only_your_own_login_ends_a_raid() {
        let steam = "/v2/account/authenticate/steam";
        let query = |user| format!("create=true&username={user}");
        assert!(is_host_login(steam, &query("765"), "765"));
        assert!(!is_host_login(steam, &query("7651"), "765"));
        assert!(!is_host_login("/v2/account", &query("765"), "765"));
        assert!(!is_host_login(steam, &query(""), ""));
    }
}
