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
#[derive(Debug, Clone)]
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

#[derive(Debug, Clone, Default)]
pub struct AiCatalog {
    /// `AIGoals` rows (the 55 `G_*` goals with their conditions).
    pub goals: Vec<GoalRow>,
    /// `AIActionsTable` archetypes.
    pub archetypes: Vec<ArchetypeRow>,
    /// `MasterAILoadouts` rows (spawner composition).
    pub loadouts: Vec<LoadoutRow>,
}

impl AiCatalog {
    pub fn is_empty(&self) -> bool {
        self.goals.is_empty() && self.archetypes.is_empty() && self.loadouts.is_empty()
    }

    /// The deduped, sorted condition keys across all goals — the extra atoms
    /// the brains' world states carry on top of the `Brain_*` vocabulary.
    pub fn condition_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .goals
            .iter()
            .flat_map(|g| g.conditions.iter().map(|c| c.key.clone()))
            .collect();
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
}