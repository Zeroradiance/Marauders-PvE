//! The pak-side AI catalog — the extracted DataTables the game's AI is
//! data-driven from (slice23 §12): `AIGoals` (55 goal names),
//! `AIActionsTable` (17 bot archetypes + `AIBrain` refs), `MasterAILoadouts`
//! (137 rows: archetype link, team, boss/squad flags, health, difficulty,
//! respawn). Loaded from a data dir (`MARAUDERS_AI_DATA_DIR`) — the game data
//! stays out of the repo; the server points at its extracted copy.
//!
//! The export carries row names + scalar fields; the nested goal-condition /
//! action-struct contents exported as null are RE-pending (deeper uasset
//! export) — the loader is lenient about them.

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

#[derive(Debug, Clone, Default)]
pub struct AiCatalog {
    /// `AIGoals` row names (the 55 `G_*` goals).
    pub goals: Vec<String>,
    /// `AIActionsTable` archetypes: (name, AIBrain ref).
    pub archetypes: Vec<(String, i64)>,
    /// `MasterAILoadouts` rows (spawner composition).
    pub loadouts: Vec<LoadoutRow>,
}

impl AiCatalog {
    pub fn is_empty(&self) -> bool {
        self.goals.is_empty() && self.archetypes.is_empty() && self.loadouts.is_empty()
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
    catalog.goals = rows(&goals).into_iter().map(|(name, _)| name).collect();
    catalog.goals.sort();

    let actions = read_json(dir, "AI/AIActionsTable.json")?;
    catalog.archetypes = rows(&actions)
        .into_iter()
        .map(|(name, row)| {
            let brain = row.get("AIBrain").and_then(|v| v.as_i64()).unwrap_or(-1);
            (name, brain)
        })
        .collect();
    catalog.archetypes.sort();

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
            r#"{"table":"AIGoals","row_struct":"AIPlans","row_count":2,"rows":{"G_Attack":{"GoalFinishingConditions":null},"G_Patrol":{"GoalFinishingConditions":null}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("AI/AIActionsTable.json"),
            r#"{"table":"AIActionsTable","row_struct":"AIAcionsArray","row_count":2,"rows":{"Rusher":{"actions":null,"AIBrain":-140},"Camper":{"actions":null,"AIBrain":-134}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("Blueprints/NodeSystem/MasterAILoadouts.json"),
            r#"{"table":"MasterAILoadouts","row_struct":"AILoadOuts","row_count":2,"rows":{"Raider01":{"AIHardness":"EAIDifficulty::Easy","AICharacter":"/Game/AI/GOAPNodeBot_Raider.GOAPNodeBot_Raider_C","TeamNumber":1,"bCaptian":false,"BossGroupID":0,"MaxHealth":85,"AIActionsRowname":"Rusher","RespawnTimeInSeconds":200},"Raider09":{"AIHardness":"EAIDifficulty::Medium","AICharacter":"/Game/AI/GOAPNodeBot_Boss.GOAPNodeBot_Boss_C","TeamNumber":1,"bCaptian":false,"BossGroupID":0,"MaxHealth":200,"AIActionsRowname":"Rusher","RespawnTimeInSeconds":2750}}}"#,
        )
        .unwrap();

        let catalog = load(&dir).unwrap();
        assert_eq!(catalog.goals, vec!["G_Attack".to_string(), "G_Patrol".to_string()]);
        assert_eq!(catalog.archetypes.len(), 2);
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