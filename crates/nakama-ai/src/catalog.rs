//! The pak-side AI catalog — the extracted DataTables the game's AI is
//! data-driven from (slice23 §12): `AIGoals` (55 goal names),
//! `AIActionsTable` (17 bot archetypes + `AIBrain` refs), `MasterAILoadouts`
//! (137 rows: archetype link, team, boss/squad flags, health, difficulty,
//! respawn). Loaded from a data dir (`MARAUDERS_AI_DATA_DIR`) — the game data
//! stays out of the repo; the server points at its extracted copy.
//!
//! The export carries the nested contents too: `GoalFinishingConditions`
//! (the `K_*` world-state keys with the polarity each goal demands) and the
//! archetypes' action-blueprint lists — decoded by ue4parse's struct-array +
//! object-array support. The loader stays lenient about missing/null fields.

use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// One `MasterAILoadouts` row — a bot the raid spawner places.
#[derive(Debug, Clone)]
pub struct LoadoutRow {
    pub name: String,
    pub hardness: String,
    pub character: String,
    pub team: i64,
    pub captain: bool,
    pub boss_group: i64,
    pub max_health: u32,
    /// The `AIActionsTable` archetype this bot runs.
    pub actions_row: String,
    pub respawn_seconds: u32,
}

/// One `GoalFinishingConditions` entry: a world-state key and the polarity the
/// goal demands — `satisfied=true` wants the key set, `false` wants it cleared.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    pub key: String,
    pub satisfied: bool,
}

/// One `AIGoals` row: the goal name plus its finishing conditions.
#[derive(Debug, Clone)]
pub struct GoalRow {
    pub name: String,
    pub conditions: Vec<Condition>,
}

/// One `AIActionsTable` row: the archetype name, its `AIBrain` asset ref, and
/// the action-blueprint names it can run (the list the raid host executes).
#[derive(Debug, Clone)]
pub struct ArchetypeRow {
    pub name: String,
    pub brain: i64,
    pub actions: Vec<String>,
}

/// One action blueprint's rule data — the CDO default overrides its class
/// carries (ue4parse `--cdos` dump), merged down the blueprint super chain:
/// a field the child does not override inherits the parent's value (e.g.
/// `A_Fire` takes its `effects` from `00_ActionParent`, whose own bag holds
/// `K_Fired` at 3s / priority 1).
#[derive(Debug, Clone)]
pub struct ActionRule {
    /// Blueprint class stem — the table's action name minus `_C` (`A_Fire`).
    pub name: String,
    /// Display `name` property, when set.
    pub display: String,
    /// `MaxSecondsForAction` — how long the action runs.
    pub duration_secs: f64,
    /// `OrderPriority` — the planner's priority dedupe key.
    pub priority: i32,
    /// `effects` — world-state keys the action sets (`true`) or clears
    /// (`false`) when it runs.
    pub effects: Vec<Condition>,
    /// `preconditions` — world-state keys the current world must already
    /// hold (same polarity) for the action to be eligible.
    pub preconditions: Vec<Condition>,
}

#[derive(Debug, Clone, Default)]
pub struct AiCatalog {
    /// `AIGoals` rows (the 55 `G_*` goals with their conditions).
    pub goals: Vec<GoalRow>,
    /// `AIActionsTable` archetypes.
    pub archetypes: Vec<ArchetypeRow>,
    /// `MasterAILoadouts` rows (spawner composition).
    pub loadouts: Vec<LoadoutRow>,
    /// Action blueprint rules (effects/priority/duration), merged along the
    /// super chain; empty until a `--cdos` dump dir is attached.
    pub action_rules: Vec<ActionRule>,
}

impl AiCatalog {
    pub fn is_empty(&self) -> bool {
        self.goals.is_empty()
            && self.archetypes.is_empty()
            && self.loadouts.is_empty()
            && self.action_rules.is_empty()
    }

    /// The deduped, sorted condition keys across all goals and action rules —
    /// the extra atoms the brains' world states carry on top of the `Brain_*`
    /// vocabulary.
    pub fn condition_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .goals
            .iter()
            .flat_map(|g| g.conditions.iter().map(|c| c.key.clone()))
            .collect();
        for rule in &self.action_rules {
            for condition in rule.effects.iter().chain(rule.preconditions.iter()) {
                keys.push(condition.key.clone());
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }
}

fn rows(value: &Value) -> Vec<(String, &Value)> {
    value
        .get("rows")
        .and_then(|r| r.as_object())
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v)).collect())
        .unwrap_or_default()
}

fn read_json(dir: &Path, rel: &str) -> Result<Value, String> {
    let path = dir.join(rel);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))
}

/// Load the three AI tables from an extracted-pak datatables dir (the dir
/// containing `AI/` and `Blueprints/`).
pub fn load(dir: &Path) -> Result<AiCatalog, String> {
    let mut catalog = AiCatalog::default();

    let goals = read_json(dir, "AI/AIGoals.json")?;
    catalog.goals = rows(&goals)
        .into_iter()
        .map(|(name, row)| GoalRow {
            name,
            conditions: row
                .get("GoalFinishingConditions")
                .and_then(|v| v.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|c| {
                            Some(Condition {
                                key: c.get("Key")?.as_str()?.to_string(),
                                satisfied: c.get("Value")?.as_bool()?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    catalog.goals.sort_by(|a, b| a.name.cmp(&b.name));

    let actions = read_json(dir, "AI/AIActionsTable.json")?;
    catalog.archetypes = rows(&actions)
        .into_iter()
        .map(|(name, row)| ArchetypeRow {
            name,
            brain: row.get("AIBrain").and_then(|v| v.as_i64()).unwrap_or(-1),
            actions: row
                .get("actions")
                .and_then(|v| v.as_array())
                .map(|items| {
                    items.iter().filter_map(|v| v.as_str().map(String::from)).collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    catalog.archetypes.sort_by(|a, b| a.name.cmp(&b.name));

    let loadouts = read_json(dir, "Blueprints/NodeSystem/MasterAILoadouts.json")?;
    for (name, row) in rows(&loadouts) {
        catalog.loadouts.push(LoadoutRow {
            name,
            hardness: row.get("AIHardness").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            character: row.get("AICharacter").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            team: row.get("TeamNumber").and_then(|v| v.as_i64()).unwrap_or(0),
            captain: row.get("bCaptian").and_then(|v| v.as_bool()).unwrap_or(false),
            boss_group: row.get("BossGroupID").and_then(|v| v.as_i64()).unwrap_or(0),
            max_health: row.get("MaxHealth").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
            actions_row: row.get("AIActionsRowname").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            respawn_seconds: row.get("RespawnTimeInSeconds").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        });
    }
    catalog.loadouts.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(catalog)
}

/// The per-class override bag from one CDO dump file (`--cdos` JSON): only
/// the fields a class actually overrides are present.
#[derive(Debug, Default)]
struct RuleOverrides {
    display: Option<String>,
    duration: Option<f64>,
    priority: Option<i32>,
    effects: Option<Vec<Condition>>,
    preconditions: Option<Vec<Condition>>,
}

fn rule_conditions(value: &Value) -> Vec<Condition> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|c| {
                    Some(Condition {
                        key: c.get("name")?.as_str()?.to_string(),
                        satisfied: c.get("value")?.as_bool()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_rule_overrides(props: &Value) -> RuleOverrides {
    let mut overrides = RuleOverrides::default();
    if let Some(items) = props.as_array() {
        for pair in items {
            let key = pair.get(0).and_then(|v| v.as_str()).unwrap_or("");
            let value = pair.get(1);
            match key {
                "name" => overrides.display = value.and_then(|v| v.as_str()).map(String::from),
                "MaxSecondsForAction" => overrides.duration = value.and_then(|v| v.as_f64()),
                "OrderPriority" => {
                    overrides.priority = value.and_then(|v| v.as_i64()).map(|v| v as i32)
                }
                "effects" => overrides.effects = value.filter(|v| !v.is_null()).map(rule_conditions),
                "preconditions" => {
                    overrides.preconditions = value.filter(|v| !v.is_null()).map(rule_conditions)
                }
                _ => {}
            }
        }
    }
    overrides
}

/// Merge one class's overrides over its (recursively merged) super class —
/// UE CDO semantics: the serialized bag holds only what the child overrides,
/// so the parent's values fill the rest. `seen` guards super-chain cycles.
fn merge_rule(
    class: &str,
    map: &HashMap<String, (Option<String>, RuleOverrides)>,
    seen: &mut Vec<String>,
) -> ActionRule {
    let mut rule = ActionRule {
        name: class.to_string(),
        display: String::new(),
        duration_secs: 0.0,
        priority: 0,
        effects: Vec::new(),
        preconditions: Vec::new(),
    };
    let Some((super_name, own)) = map.get(class) else {
        return rule;
    };
    if seen.iter().any(|s| s == class) {
        return rule;
    }
    seen.push(class.to_string());
    if let Some(super_class) = super_name {
        if map.contains_key(super_class) {
            rule = merge_rule(super_class, map, seen);
        }
    }
    rule.name = class.to_string();
    if let Some(display) = &own.display {
        rule.display = display.clone();
    }
    if let Some(duration) = own.duration {
        rule.duration_secs = duration;
    }
    if let Some(priority) = own.priority {
        rule.priority = priority;
    }
    if let Some(effects) = &own.effects {
        rule.effects = effects.clone();
    }
    if let Some(preconditions) = &own.preconditions {
        rule.preconditions = preconditions.clone();
    }
    rule
}

/// Load the action rule data from a ue4parse `--cdos` dump dir (the JSONs
/// over `RaidGame/Content/AI/Actions/AllActions`): every blueprint class's
/// CDO override bag, merged down the super chain recorded per package.
pub fn load_action_rules(dir: &Path) -> Result<Vec<ActionRule>, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let mut map: HashMap<String, (Option<String>, RuleOverrides)> = HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let stem = match path.file_stem() {
            Some(s) => s.to_string_lossy().to_string(),
            None => continue,
        };
        if stem == "manifest" {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let doc: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))?;
        let super_name = doc
            .get("super")
            .and_then(|v| v.as_str())
            .map(|s| s.trim_end_matches("_C").to_string());
        let props = doc
            .get("cdos")
            .and_then(|v| v.as_array())
            .and_then(|items| items.first())
            .and_then(|cdo| cdo.get("properties"))
            .cloned()
            .unwrap_or(Value::Null);
        map.insert(stem, (super_name, parse_rule_overrides(&props)));
    }
    let mut rules: Vec<ActionRule> = map
        .keys()
        .map(|class| merge_rule(class, &map, &mut Vec::new()))
        .collect();
    rules.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_tables_leniently() {
        let dir = std::env::temp_dir().join(format!("nakama-ai-catalog-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("AI")).unwrap();
        std::fs::create_dir_all(dir.join("Blueprints/NodeSystem")).unwrap();
        std::fs::write(
            dir.join("AI/AIGoals.json"),
            r#"{"table":"AIGoals","row_struct":"AIPlans","row_count":2,"rows":{"G_Attack":{"GoalFinishingConditions":[{"Key":"K_Fired","Value":true},{"Key":"K_Stealth","Value":false}]},"G_Patrol":{"GoalFinishingConditions":null}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("AI/AIActionsTable.json"),
            r#"{"table":"AIActionsTable","row_struct":"AIAcionsArray","row_count":2,"rows":{"Rusher":{"actions":["A_Rush_C","A_Fire_C"],"AIBrain":-140},"Camper":{"actions":null,"AIBrain":-134}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("Blueprints/NodeSystem/MasterAILoadouts.json"),
            r#"{"table":"MasterAILoadouts","row_struct":"AILoadOuts","row_count":2,"rows":{"Raider01":{"AIHardness":"EAIDifficulty::Easy","AICharacter":"/Game/AI/GOAPNodeBot_Raider.GOAPNodeBot_Raider_C","TeamNumber":1,"bCaptian":false,"BossGroupID":0,"MaxHealth":85,"AIActionsRowname":"Rusher","RespawnTimeInSeconds":200},"Raider09":{"AIHardness":"EAIDifficulty::Medium","AICharacter":"/Game/AI/GOAPNodeBot_Boss.GOAPNodeBot_Boss_C","TeamNumber":1,"bCaptian":false,"BossGroupID":0,"MaxHealth":200,"AIActionsRowname":"Rusher","RespawnTimeInSeconds":2750}}}"#,
        )
        .unwrap();

        let catalog = load(&dir).unwrap();
        assert_eq!(
            catalog.goals.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            vec!["G_Attack", "G_Patrol"]
        );
        let attack = &catalog.goals[0];
        assert_eq!(attack.conditions.len(), 2);
        assert_eq!(attack.conditions[0].key, "K_Fired");
        assert!(attack.conditions[0].satisfied);
        assert_eq!(attack.conditions[1].key, "K_Stealth");
        assert!(!attack.conditions[1].satisfied);
        // null conditions stay empty, not a parse failure
        assert!(catalog.goals[1].conditions.is_empty());
        assert_eq!(catalog.condition_keys(), vec!["K_Fired".to_string(), "K_Stealth".to_string()]);
        assert_eq!(catalog.archetypes.len(), 2);
        let rusher = catalog.archetypes.iter().find(|a| a.name == "Rusher").unwrap();
        assert_eq!(rusher.actions, vec!["A_Rush_C".to_string(), "A_Fire_C".to_string()]);
        assert_eq!(rusher.brain, -140);
        let camper = catalog.archetypes.iter().find(|a| a.name == "Camper").unwrap();
        assert!(camper.actions.is_empty());
        assert_eq!(catalog.loadouts.len(), 2);
        let boss = catalog.loadouts.iter().find(|l| l.name == "Raider09").unwrap();
        assert_eq!(boss.max_health, 200);
        assert_eq!(boss.actions_row, "Rusher");
        assert_eq!(boss.respawn_seconds, 2750);
        assert_eq!(boss.team, 1);
        assert!(!boss.captain);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn action_rules_merge_down_the_super_chain() {
        let dir =
            std::env::temp_dir().join(format!("nakama-ai-rules-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("00_ActionParent.json"),
            r#"{"package":"None","source":"00_ActionParent.json","super":null,"cdos":[{"name":"Default__00_ActionParent_C","class":"00_ActionParent_C","index":13,"outer":0,"size":257,"complete":true,"consumed":257,"properties":[["name","Fire"],["MaxSecondsForAction",3],["OrderPriority",1],["effects",[{"name":"K_Fired","value":true}]]]}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("A_Fire.json"),
            r#"{"package":"None","source":"A_Fire.json","super":"00_ActionParent_C","cdos":[{"name":"Default__A_Fire_C","class":"A_Fire_C","index":8,"outer":0,"size":126,"complete":true,"consumed":126,"properties":[["UberGraphFrame",null],["Boned Aimed At",["spine_02"]]]}]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("A_WalkStalker.json"),
            r#"{"package":"None","source":"A_WalkStalker.json","super":"00_ActionParent_C","cdos":[{"name":"Default__A_WalkStalker_C","class":"A_WalkStalker_C","index":7,"outer":0,"size":471,"complete":true,"consumed":471,"properties":[["name","WalkStalker"],["MaxSecondsForAction",5],["OrderPriority",0],["effects",[{"name":"K_PushedPlayer","value":true},{"name":"K_Stealth","value":false}]]]}]}"#,
        )
        .unwrap();

        let rules = load_action_rules(&dir).unwrap();
        let fire = rules.iter().find(|r| r.name == "A_Fire").unwrap();
        // inherits the parent's effects + duration; overrides only priority-adjacent fields
        assert_eq!(
            fire.effects,
            vec![Condition { key: "K_Fired".to_string(), satisfied: true }]
        );
        assert_eq!(fire.duration_secs, 3.0);
        assert_eq!(fire.priority, 1);
        assert_eq!(fire.display, "Fire");
        // the child's own effects replace the parent's wholesale
        let stalker = rules.iter().find(|r| r.name == "A_WalkStalker").unwrap();
        assert_eq!(stalker.effects.len(), 2);
        assert_eq!(stalker.effects[0].key, "K_PushedPlayer");
        assert!(!stalker.effects[1].satisfied);
        assert_eq!(stalker.priority, 0);
        std::fs::remove_dir_all(&dir).ok();
    }
}