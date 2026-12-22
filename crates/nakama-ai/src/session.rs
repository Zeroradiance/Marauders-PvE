//! The raid-AI session layer — per-raid bot rosters riding on the brains.
//!
//! A raid host (or the backend driving a raid) opens one session per raid,
//! spawns bots from the catalog's loadout rows (`MasterAILoadouts`: team,
//! captain, boss group, health, respawn), feeds perception into them, and
//! ticks their brains. Grounded in slice23 §7.5: events drive world-state
//! updates (set/clear atoms → dirty → replan) — but the event→atom mapping
//! table is perception-side data still pending RE, so injected events are
//! kept opaque (recorded, not interpreted) until that data lands. Respawn
//! resets the brain through the exe's `ResetWorldState` mutator (§7.1).
//!
//! This is the server-side brain's roster/lifecycle backbone (the ORBIT/SAIN
//! pattern: server-side state and decisions, thin consumer execution); the
//! wire surface to a raid host (realtime channel / bridge) rides on the
//! snapshots this layer produces.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::atoms::GoapEvent;
use crate::catalog::{AiCatalog, Condition, LoadoutRow};
use crate::planner::{Action, Goal, Planner, Step};
use crate::world::AtomTable;

use super::AiBrain;

/// The world-state table the session's brains run on: the `Brain_*` vocabulary
/// plus the catalog's `K_*` condition keys, so the bridge can feed either by
/// name.
fn session_atoms(catalog: &AiCatalog) -> AtomTable {
    AtomTable::with_extras(&catalog.condition_keys())
}

/// The planner built for one bot: the catalog's real goal rows (each goal's
/// finishing conditions become its required/cleared desired atoms, the
/// `Value` polarity) plus the action rules of the bot's archetype. A blueprint
/// in the archetype's action list becomes a planner `Action` when its rule
/// data (the CDO dump merged down the super chain) is attached; conditions map
/// to world-state ids by name. Without rule data the archetype's actions stay
/// out of the planner — brains then select real goals (phase A) but cannot
/// start actions yet.
///
/// Tier is an honest gap: the per-action tier value (the field executeGOAP
/// compares against the controller's current tier) is not in the CDO bags —
/// and the exe's executeGOAP holds no tier table either, just the priority
/// gate (MOD-AUDIT.md increment 3) — so every action starts at tier 0 and
/// the executor's same-tier hold engages after the first start.
fn brain_planner(catalog: &AiCatalog, atoms: &AtomTable, actions_row: &str) -> Planner {
    let goals = catalog
        .goals
        .iter()
        .enumerate()
        .filter_map(|(idx, row)| {
            let mut required = Vec::new();
            let mut negated = Vec::new();
            for condition in &row.conditions {
                if let Some(id) = atoms.id(&condition.key) {
                    if condition.satisfied {
                        required.push(id);
                    } else {
                        negated.push(id);
                    }
                }
            }
            if required.is_empty() {
                return None;
            }
            Some(Goal {
                id: idx as u32,
                name: row.name.clone(),
                priority: 0,
                atoms: required,
                negated,
            })
        })
        .collect();
    let blueprint_names = catalog
        .archetypes
        .iter()
        .find(|a| a.name == actions_row)
        .map(|a| a.actions.clone())
        .unwrap_or_default();
    let actions = blueprint_names
        .iter()
        .enumerate()
        .filter_map(|(idx, name)| {
            let class = name.trim_end_matches("_C");
            let rule = catalog.action_rules.iter().find(|r| r.name == class)?;
            Some(Action {
                id: idx as u32,
                name: name.clone(),
                priority: u16::try_from(rule.priority.max(0)).unwrap_or(0),
                tier: 0,
                effects: rule_conditions(atoms, &rule.effects),
                preconditions: rule_conditions(atoms, &rule.preconditions),
            })
        })
        .collect();
    Planner { goals, actions }
}

/// The rule's conditions mapped to world-state ids (unknown keys drop).
fn rule_conditions(atoms: &AtomTable, conditions: &[Condition]) -> Vec<(u16, bool)> {
    conditions
        .iter()
        .filter_map(|c| atoms.id(&c.key).map(|id| (id, c.satisfied)))
        .collect()
}

/// One bot in a raid: its catalog loadout, its brain, and lifecycle state.
pub struct RaidBot {
    pub slot: u32,
    pub loadout: LoadoutRow,
    pub brain: AiBrain,
    pub alive: bool,
    /// Absolute tick time the bot respawns at (0 while alive).
    pub respawn_at: u64,
    pub last_step: Step,
    pub last_event: GoapEvent,
}

/// One open raid: the bot roster for a match/battle session id.
pub struct RaidAiSession {
    pub match_id: String,
    pub bots: Vec<RaidBot>,
}

impl RaidAiSession {
    /// JSON view for a raid host / admin consumer (the server carries state,
    /// the host executes — thin-consumer pattern).
    pub fn snapshot(&self) -> Value {
        json!({
            "match_id": self.match_id,
            "bots": self.bots.iter().map(bot_snapshot).collect::<Vec<_>>(),
        })
    }
}

fn step_name(step: &Step) -> String {
    match step {
        Step::Idle => "idle".to_string(),
        Step::Hold => "hold".to_string(),
        Step::Start(id) => format!("start:{id}"),
    }
}

fn event_name(event: &GoapEvent) -> &'static str {
    match event {
        GoapEvent::None => "None",
        GoapEvent::SeenPlayer => "SeenPlayer",
        GoapEvent::HearPlayer => "HearPlayer",
        GoapEvent::BeenDamaged => "BeenDamaged",
        GoapEvent::LostPlayer => "LostPlayer",
        GoapEvent::FoundPlayer => "FoundPlayer",
    }
}

fn bot_snapshot(bot: &RaidBot) -> Value {
    json!({
        "slot": bot.slot,
        "name": bot.loadout.name,
        "character": bot.loadout.character,
        "team": bot.loadout.team,
        "captain": bot.loadout.captain,
        "boss_group": bot.loadout.boss_group,
        "max_health": bot.loadout.max_health,
        "actions_row": bot.loadout.actions_row,
        "alive": bot.alive,
        "respawn_at": bot.respawn_at,
        "last_step": step_name(&bot.last_step),
        "last_event": event_name(&bot.last_event),
        "last_goal": bot.brain.last_goal,
        "last_action": bot.brain.last_action,
    })
}

/// Holds one session per open raid, keyed by the same match/battle id the MM
/// session payload uses.
pub struct RaidAiManager {
    catalog: AiCatalog,
    sessions: Mutex<HashMap<String, RaidAiSession>>,
}

impl RaidAiManager {
    pub fn new(catalog: AiCatalog) -> Self {
        Self { catalog, sessions: Mutex::new(HashMap::new()) }
    }

    pub fn catalog(&self) -> &AiCatalog {
        &self.catalog
    }

    pub fn list(&self) -> Vec<String> {
        let guard = self.sessions.lock().unwrap();
        let mut ids: Vec<String> = guard.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// Open a raid session, spawning one bot per named loadout row. Unknown
    /// names are rejected, never silently dropped. Each bot's planner rides the
    /// catalog's real goal rows (condition atoms with polarity) plus its
    /// archetype's action rules — with rule data the brain executes actions
    /// (effects land in the current world); without it, goal selection and
    /// lifecycle work either way.
    pub fn open(&self, match_id: &str, loadout_names: &[String]) -> Result<usize, String> {
        let mut guard = self.sessions.lock().unwrap();
        if guard.contains_key(match_id) {
            return Err(format!("raid ai session {match_id} already open"));
        }
        let atoms = session_atoms(&self.catalog);
        let mut bots = Vec::new();
        for (slot, name) in loadout_names.iter().enumerate() {
            let row = self
                .catalog
                .loadouts
                .iter()
                .find(|r| r.name == *name)
                .ok_or_else(|| format!("unknown loadout row {name}"))?;
            let planner = brain_planner(&self.catalog, &atoms, &row.actions_row);
            bots.push(RaidBot {
                slot: slot as u32,
                loadout: row.clone(),
                brain: AiBrain::new(planner, atoms.clone()),
                alive: true,
                respawn_at: 0,
                last_step: Step::Idle,
                last_event: GoapEvent::None,
            });
        }
        let count = bots.len();
        guard.insert(
            match_id.to_string(),
            RaidAiSession { match_id: match_id.to_string(), bots },
        );
        Ok(count)
    }

    pub fn close(&self, match_id: &str) -> bool {
        self.sessions.lock().unwrap().remove(match_id).is_some()
    }

    pub fn snapshot(&self, match_id: &str) -> Option<Value> {
        self.sessions.lock().unwrap().get(match_id).map(RaidAiSession::snapshot)
    }

    /// Take a bot down (the combat stack reports the kill); it respawns
    /// `respawn_seconds` later from the loadout row.
    pub fn kill(&self, match_id: &str, slot: u32, now: u64) -> Result<(), String> {
        let mut guard = self.sessions.lock().unwrap();
        let session = guard
            .get_mut(match_id)
            .ok_or_else(|| format!("no raid ai session {match_id}"))?;
        let bot = session
            .bots
            .iter_mut()
            .find(|b| b.slot == slot)
            .ok_or_else(|| format!("no bot slot {slot} in raid ai session {match_id}"))?;
        if !bot.alive {
            return Err(format!("bot {slot} is already down"));
        }
        bot.alive = false;
        bot.respawn_at = now + u64::from(bot.loadout.respawn_seconds);
        bot.last_step = Step::Idle;
        Ok(())
    }

    /// Perception feed: an `ERaidGOAPEvent` the bot's character stack
    /// reported. Kept opaque (recorded as the bot's last event) until the
    /// event→atom mapping data is RE'd — slice23 §7.5 documents the mechanism
    /// (events → atom set/clear → dirty → replan), not the mapping table.
    pub fn inject_event(&self, match_id: &str, slot: u32, event: GoapEvent) -> Result<(), String> {
        let mut guard = self.sessions.lock().unwrap();
        let session = guard
            .get_mut(match_id)
            .ok_or_else(|| format!("no raid ai session {match_id}"))?;
        let bot = session
            .bots
            .iter_mut()
            .find(|b| b.slot == slot)
            .ok_or_else(|| format!("no bot slot {slot} in raid ai session {match_id}"))?;
        bot.last_event = event;
        Ok(())
    }

    /// Atom feed from the perception bridge — the exe's `updateCurrentWorld`
    /// path: set/clear a `Brain_*` atom in the bot's current or desired world
    /// state by name.
    pub fn set_atom(
        &self,
        match_id: &str,
        slot: u32,
        atom: &str,
        on: bool,
        current: bool,
    ) -> Result<(), String> {
        let mut guard = self.sessions.lock().unwrap();
        let session = guard
            .get_mut(match_id)
            .ok_or_else(|| format!("no raid ai session {match_id}"))?;
        let bot = session
            .bots
            .iter_mut()
            .find(|b| b.slot == slot)
            .ok_or_else(|| format!("no bot slot {slot} in raid ai session {match_id}"))?;
        if current {
            bot.brain.set_current_atom(atom, on);
        } else {
            bot.brain.set_desired_atom(atom, on);
        }
        Ok(())
    }

    /// One raid tick: respawn bots whose time came (with a `ResetWorldState`
    /// brain reset), tick living brains, return the session snapshot.
    pub fn tick(&self, match_id: &str, now: u64) -> Result<Value, String> {
        let mut guard = self.sessions.lock().unwrap();
        let session = guard
            .get_mut(match_id)
            .ok_or_else(|| format!("no raid ai session {match_id}"))?;
        for bot in &mut session.bots {
            if !bot.alive {
                if bot.respawn_at != 0 && now >= bot.respawn_at {
                    bot.alive = true;
                    bot.respawn_at = 0;
                    bot.brain.reset();
                    bot.last_event = GoapEvent::None;
                }
                continue;
            }
            bot.last_step = bot.brain.tick();
        }
        Ok(session.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ArchetypeRow, ActionRule, Condition, GoalRow};

    fn row(name: &str, team: i64, captain: bool, respawn: u32) -> LoadoutRow {
        LoadoutRow {
            name: name.to_string(),
            hardness: "Normal".to_string(),
            character: "Character_Bandit".to_string(),
            team,
            captain,
            boss_group: 0,
            max_health: 100,
            actions_row: "Rifleman".to_string(),
            respawn_seconds: respawn,
        }
    }

    fn catalog() -> AiCatalog {
        AiCatalog {
            goals: vec![GoalRow {
                name: "G_Rush".to_string(),
                conditions: vec![
                    Condition { key: "Brain_ImIMoving".to_string(), satisfied: true },
                    Condition { key: "K_Quiet".to_string(), satisfied: false },
                ],
            }],
            archetypes: vec![ArchetypeRow {
                name: "Rifleman".to_string(),
                brain: 1,
                actions: vec!["A_Shoot_C".to_string()],
            }],
            loadouts: vec![
                row("Bandit_Rifle", 1, false, 30),
                row("Bandit_Boss", 2, true, 60),
            ],
            action_rules: vec![],
        }
    }

    #[test]
    fn open_spawns_roster_and_rejects_unknown_names() {
        let m = RaidAiManager::new(catalog());
        let n = m.open("raid-1", &["Bandit_Rifle".to_string(), "Bandit_Boss".to_string()]).unwrap();
        assert_eq!(n, 2);
        let snap = m.snapshot("raid-1").unwrap();
        assert_eq!(snap["bots"][0]["name"], "Bandit_Rifle");
        assert_eq!(snap["bots"][0]["team"], 1);
        assert_eq!(snap["bots"][1]["captain"], true);
        // unknown names rejected, not dropped
        assert!(m.open("raid-2", &["Nope".to_string()]).is_err());
        // duplicate session rejected
        assert!(m.open("raid-1", &["Bandit_Rifle".to_string()]).is_err());
        assert_eq!(m.list(), vec!["raid-1".to_string()]);
        assert!(m.close("raid-1"));
        assert!(!m.close("raid-1"));
    }

    #[test]
    fn kill_then_respawn_resets_the_brain() {
        let m = RaidAiManager::new(catalog());
        m.open("raid-1", &["Bandit_Rifle".to_string()]).unwrap();
        m.set_atom("raid-1", 0, "Brain_ImIMoving", true, false).unwrap();
        m.kill("raid-1", 0, 100).unwrap();
        assert!(m.kill("raid-1", 0, 100).is_err(), "double kill rejected");
        // still down one tick before the respawn time (100 + 30)
        let snap = m.tick("raid-1", 129).unwrap();
        assert_eq!(snap["bots"][0]["alive"], false);
        assert_eq!(snap["bots"][0]["respawn_at"], 130);
        // respawn clears the world state (ResetWorldState)
        let snap = m.tick("raid-1", 130).unwrap();
        assert_eq!(snap["bots"][0]["alive"], true);
        assert_eq!(snap["bots"][0]["last_event"], "None");
        let guard = m.sessions.lock().unwrap();
        let bot = &guard["raid-1"].bots[0];
        let moving = bot.brain.atoms.id("Brain_ImIMoving").unwrap();
        assert!(!bot.brain.desired.contains(moving), "respawn reset the desired world");
    }

    #[test]
    fn tick_steps_living_brains_and_records_events() {
        let m = RaidAiManager::new(catalog());
        m.open("raid-1", &["Bandit_Rifle".to_string(), "Bandit_Boss".to_string()]).unwrap();
        m.inject_event("raid-1", 1, GoapEvent::SeenPlayer).unwrap();
        let snap = m.tick("raid-1", 10).unwrap();
        // empty planner -> brains idle honestly; the event is recorded
        assert_eq!(snap["bots"][0]["last_step"], "idle");
        assert_eq!(snap["bots"][1]["last_event"], "SeenPlayer");
        assert!(m.tick("raid-9", 10).is_err(), "unknown session errors");
    }

    #[test]
    fn brains_select_real_goals_with_polarity() {
        let m = RaidAiManager::new(catalog());
        m.open("raid-1", &["Bandit_Rifle".to_string()]).unwrap();
        // nothing desired yet -> no goal selected
        let snap = m.tick("raid-1", 1).unwrap();
        assert!(snap["bots"][0]["last_goal"].is_null());
        // the negated key wanted -> the goal is disqualified
        m.set_atom("raid-1", 0, "K_Quiet", true, false).unwrap();
        let snap = m.tick("raid-1", 2).unwrap();
        assert!(snap["bots"][0]["last_goal"].is_null());
        // required key wanted + negated key cleared -> the real goal matches
        m.set_atom("raid-1", 0, "Brain_ImIMoving", true, false).unwrap();
        m.set_atom("raid-1", 0, "K_Quiet", false, false).unwrap();
        let snap = m.tick("raid-1", 3).unwrap();
        assert_eq!(snap["bots"][0]["last_goal"], "G_Rush");
        // no action rule data yet -> execution stays idle
        assert_eq!(snap["bots"][0]["last_step"], "idle");
    }

    #[test]
    fn brains_execute_selected_actions_effects() {
        let mut cat = catalog();
        // the Rifleman archetype lists A_Shoot_C; its rule data (CDO bag merged
        // down the super chain) makes the brain able to execute it
        cat.action_rules = vec![ActionRule {
            name: "A_Shoot".to_string(),
            display: "Shoot".to_string(),
            duration_secs: 3.0,
            priority: 1,
            effects: vec![
                Condition { key: "Brain_ImIMoving".to_string(), satisfied: true },
                Condition { key: "K_Quiet".to_string(), satisfied: false },
            ],
            preconditions: vec![],
        }];
        let m = RaidAiManager::new(cat);
        m.open("raid-1", &["Bandit_Rifle".to_string()]).unwrap();
        // perception had K_Quiet on — starting A_Shoot must clear it
        m.set_atom("raid-1", 0, "K_Quiet", true, true).unwrap();
        // G_Rush wants Brain_ImIMoving set (K_Quiet not in the desired state)
        m.set_atom("raid-1", 0, "Brain_ImIMoving", true, false).unwrap();
        let snap = m.tick("raid-1", 1).unwrap();
        assert_eq!(snap["bots"][0]["last_goal"], "G_Rush");
        assert_eq!(snap["bots"][0]["last_step"], "start:0");
        // the started action's effects landed in the bot's current world
        let guard = m.sessions.lock().unwrap();
        let bot = &guard["raid-1"].bots[0];
        let moving = bot.brain.atoms.id("Brain_ImIMoving").unwrap();
        let quiet = bot.brain.atoms.id("K_Quiet").unwrap();
        assert!(bot.brain.current.contains(moving), "set-effect landed");
        assert!(!bot.brain.current.contains(quiet), "clear-effect landed");
    }
}