//! Rules upstream's stand-in keeps about the items in the stash (`backend/nakama_standin.py`, upstream #370).
//! An item's value is `{"value": "key-row-stack-condition-column-row-rotated-container[-attachments]", "equip": ..}`;
//! the container is a slot name (`Stash`, `Bag`) or the key of the bag or box the item is in.

use std::collections::{HashMap, HashSet};

use nakama_storage::StorageOpWrite;
use serde_json::{json, Value};

/// How long after a raid the containers that stayed home are watched.
const HOME_TTL: u64 = 1800;

/// The item's fields, from a value as stored (JSON text) or as the game sends it (an object).
fn fields(value: &Value) -> Option<Vec<String>> {
    let parsed;
    let value = match value {
        Value::String(text) => {
            parsed = serde_json::from_str::<Value>(text).ok()?;
            &parsed
        }
        other => other,
    };
    let fields: Vec<String> = value["value"].as_str()?.split('-').map(str::to_string).collect();
    (fields.len() >= 8).then_some(fields)
}

/// Every field but the key: two items can't share a cell, so two alike in this are one item written twice.
fn place(value: &Value) -> Option<String> {
    Some(fields(value)?[1..].join("-"))
}

/// How deep each item sits (0 = not in another item). Listed by this, a container always comes before what is in
/// it; by key alone a stash over one page listed items before their bag and the lobby showed the bag empty.
pub(crate) fn depths<'a>(items: impl Iterator<Item = (&'a str, &'a Value)>) -> HashMap<String, usize> {
    let held: HashMap<&str, Option<String>> = items.map(|(k, v)| (k, fields(v).map(|f| f[7].clone()))).collect();
    held.keys()
        .map(|&key| {
            let (mut at, mut seen) = (key, HashSet::from([key]));
            while let Some(Some(parent)) = held.get(at) {
                let Some((&parent, _)) = held.get_key_value(parent.as_str()) else { break };
                if !seen.insert(parent) {
                    break;
                }
                at = parent;
            }
            (key.to_string(), seen.len() - 1)
        })
        .collect()
}

fn places(inventory: &Value) -> HashSet<String> {
    inventory.as_object().into_iter().flatten().filter_map(|(_, o)| place(&o["value"])).collect()
}

/// A raid ended: remembers the containers that stayed in the stash. Loot can only sit in bags that went in.
pub(crate) fn mark_home(doc: &mut Value, now: u64) {
    let Some(inventory) = doc["storage"]["inventory"].as_object() else { return };
    let mut keys: Vec<String> = inventory
        .values()
        .filter_map(|o| Some(fields(&o["value"])?.swap_remove(7)))
        .filter(|parent| inventory.contains_key(parent))
        .collect();
    keys.sort();
    keys.dedup();
    doc["home_containers"] = json!({"keys": keys, "at": now});
}

/// Takes out of `ops` the new inventory items that must not be stored, and returns them: a copy of an item already
/// in that place, a key refused before, or (in the first write of new items after a raid) an item put into a
/// container that never left the stash. The game is still told they were written.
pub(crate) fn refuse(doc: &mut Value, ops: &mut Vec<StorageOpWrite>, now: u64) -> Vec<StorageOpWrite> {
    let is_new = |doc: &Value, op: &StorageOpWrite| {
        op.collection == "inventory" && doc["storage"]["inventory"][&op.key].is_null()
    };
    let mut home: HashSet<String> = HashSet::new();
    let stale = doc["home_containers"]["at"].as_u64().is_some_and(|at| now.saturating_sub(at) > HOME_TTL);
    if stale || (doc["home_containers"].is_object() && ops.iter().any(|op| is_new(doc, op))) {
        if let Some(mark) = doc.as_object_mut().and_then(|d| d.remove("home_containers")) {
            if !stale {
                home = mark["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect();
            }
        }
    }
    let mut dropped: Vec<String> =
        doc["dropped_twins"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(str::to_string)).collect();
    let mut taken = places(&doc["storage"]["inventory"]);
    // the game can name one item twice in a write: the second is that item again, not a copy of it
    let mut taken_keys: HashSet<String> = HashSet::new();
    let (kept, refused): (Vec<_>, Vec<_>) = std::mem::take(ops).into_iter().partition(|op| {
        if !is_new(doc, op) || taken_keys.contains(&op.key) {
            return true;
        }
        let stray = fields(&op.value).is_some_and(|f| home.contains(&f[7]));
        let twin = place(&op.value).is_some_and(|p| !taken.insert(p));
        let again = dropped.contains(&op.key);
        if (stray || twin) && !again {
            dropped.push(op.key.clone());
        }
        let keep = !(stray || twin || again);
        if keep {
            taken_keys.insert(op.key.clone());
        }
        keep
    });
    *ops = kept;
    if !refused.is_empty() {
        // the game lists the stash again at each login, so old keys don't come back
        let from = dropped.len().saturating_sub(1000);
        doc["dropped_twins"] = json!(&dropped[from..]);
        let keys: Vec<&str> = refused.iter().map(|op| op.key.as_str()).collect();
        eprintln!("stash: not stored (a copy, or not raid loot): {keys:?}");
    }
    refused
}

/// Removes items that are copies of an older item in the same place (a space-gate extraction once wrote a whole
/// stash's container contents again). What was in a removed container moves into the one that stays. Returns how
/// many went.
pub(crate) fn drop_twins(doc: &mut Value) -> usize {
    let Some(inventory) = doc["storage"]["inventory"].as_object_mut() else { return 0 };
    let mut gone = 0;
    loop {
        let mut oldest: Vec<(&String, &Value)> = inventory.iter().collect();
        oldest.sort_by_key(|(key, o)| (o["create_time"].as_str().unwrap_or(""), key.as_str()));
        let mut seen: HashMap<String, &String> = HashMap::new();
        let mut twins: Vec<(String, String)> = Vec::new();
        for (key, o) in oldest {
            let Some(p) = place(&o["value"]) else { continue };
            match seen.get(&p) {
                Some(keep) => twins.push((key.clone(), keep.to_string())),
                None => {
                    seen.insert(p, key);
                }
            }
        }
        if twins.is_empty() {
            return gone;
        }
        for (twin, keep) in twins {
            inventory.remove(&twin);
            gone += 1;
            for o in inventory.values_mut() {
                let Some(mut f) = fields(&o["value"]).filter(|f| f[7] == twin) else { continue };
                f[7] = keep.clone();
                let Some(text) = o["value"].as_str() else { continue };
                let Ok(mut value) = serde_json::from_str::<Value>(text) else { continue };
                value["value"] = f.join("-").into();
                o["value"] = value.to_string().into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(value: &str, created: &str) -> Value {
        json!({"value": json!({"value": value, "equip": false}).to_string(), "create_time": created})
    }

    fn op(key: &str, value: &str) -> StorageOpWrite {
        StorageOpWrite {
            owner_id: "u".into(), collection: "inventory".into(), key: key.into(), value: json!({"value": value}),
            version: String::new(), permission_read: None, permission_write: None,
        }
    }

    /// A bag (9) in the stash with a box (5) in it, and ammo (1) in the box.
    fn stash() -> Value {
        json!({"storage": {"inventory": {
            "1": stored("1-Ammo-60-0-0-0-0-5", "a"),
            "5": stored("5-Box-1-1-0-0-0-9", "a"),
            "9": stored("9-Bag-1-1-0-0-0-Stash", "a"),
        }}})
    }

    fn keys(ops: &[StorageOpWrite]) -> Vec<&str> {
        ops.iter().map(|o| o.key.as_str()).collect()
    }

    #[test]
    fn a_container_is_shallower_than_what_is_in_it() {
        let doc = stash();
        let items = doc["storage"]["inventory"].as_object().unwrap();
        let depth = depths(items.iter().map(|(k, o)| (k.as_str(), &o["value"])));
        assert_eq!((depth["9"], depth["5"], depth["1"]), (0, 1, 2));
        // two bags in each other (a broken save) still end
        let ring = [stored("1-Bag-1-1-0-0-0-2", "a"), stored("2-Bag-1-1-0-0-0-1", "a")];
        let depth = depths([("1", &ring[0]["value"]), ("2", &ring[1]["value"])].into_iter());
        assert_eq!((depth["1"], depth["2"]), (1, 1));
    }

    #[test]
    fn a_new_copy_in_the_same_place_is_not_stored_then_or_later() {
        let mut doc = stash();
        let mut ops = vec![op("70", "70-Ammo-60-0-0-0-0-5"), op("71", "71-Ammo-30-0-0-0-0-5")];
        assert_eq!(keys(&refuse(&mut doc, &mut ops, 0)), ["70"]);
        assert_eq!(keys(&ops), ["71"]);
        let mut again = vec![op("70", "70-Ammo-60-0-3-3-0-Stash"), op("1", "1-Ammo-60-0-0-0-0-5")];
        assert_eq!(keys(&refuse(&mut doc, &mut again, 0)), ["70"]);
        assert_eq!(keys(&again), ["1"], "writing an item you have is never refused");
    }

    #[test]
    fn one_item_twice_in_one_write_is_still_that_item() {
        let mut doc = stash();
        let mut ops = vec![op("70", "70-Gun-1-1-0-0-0-Stash"), op("70", "70-Gun-1-1-0-0-0-Stash")];
        assert!(refuse(&mut doc, &mut ops, 0).is_empty());
        assert_eq!(keys(&ops), ["70", "70"]);
        assert!(doc["dropped_twins"].is_null());
    }

    #[test]
    fn after_a_raid_new_items_in_a_bag_that_stayed_home_are_not_loot() {
        let mut doc = stash();
        mark_home(&mut doc, 100);
        assert_eq!(doc["home_containers"]["keys"], json!(["5", "9"]));
        // a write with nothing new leaves the mark for the one that brings the loot
        let mut moved = vec![op("9", "9-Bag-1-1-2-0-0-Stash")];
        refuse(&mut doc, &mut moved, 101);
        assert!(doc["home_containers"].is_object());
        let mut loot = vec![op("80", "80-Gold-1-1-2-2-0-9"), op("81", "81-Gold-1-1-0-0-0-Stash")];
        assert_eq!(keys(&refuse(&mut doc, &mut loot, 102)), ["80"]);
        assert_eq!(keys(&loot), ["81"]);
        // only that first one
        let mut bought = vec![op("82", "82-Gold-1-1-3-3-0-9")];
        assert!(refuse(&mut doc, &mut bought, 103).is_empty());
        // and not for ever
        mark_home(&mut doc, 100);
        let mut late = vec![op("83", "83-Gold-1-1-4-4-0-9")];
        assert!(refuse(&mut doc, &mut late, 100 + HOME_TTL + 1).is_empty());
    }

    #[test]
    fn twins_in_a_save_go_and_their_contents_stay() {
        let mut doc = stash();
        let inventory = &mut doc["storage"]["inventory"];
        inventory["55"] = stored("55-Box-1-1-0-0-0-9", "b");
        inventory["2"] = stored("2-Gun-1-1-1-0-0-55", "b");
        inventory["11"] = stored("11-Ammo-60-0-0-0-0-55", "b");
        assert_eq!(drop_twins(&mut doc), 2);
        let inventory = doc["storage"]["inventory"].as_object().unwrap();
        let mut left: Vec<&str> = inventory.keys().map(String::as_str).collect();
        left.sort();
        assert_eq!(left, ["1", "2", "5", "9"]);
        assert_eq!(fields(&inventory["2"]["value"]).unwrap()[7], "5");
        assert_eq!(drop_twins(&mut doc), 0);
    }
}
