//! nakama-ai — the server-side AI brain for the Nakama Rust port.
//!
//! The game's AI is a GOAP controller over a bitset world state (slice10/23):
//! bots are player-characters (`ARaidNodeBot → ARaidBot → ARaidCharacter`),
//! driven by a priority-ordered goal-regression planner whose behavior data is
//! pak-side (goals/actions/loadouts). This crate ports the brain side — the
//! planner mechanics (slice23 §3-5) + the atom/world-state model (§4/§7.4) +
//! the pak catalog loader — so a server-hosted raid can run real AI server-side
//! (the ORBIT/SAIN pattern: server-side brain/config, thin client execution).
//!
//! The `AiBrain` is the per-bot loop: perception feeds atom updates, the world
//! state goes dirty, the planner regenerates when versions differ, and the
//! priority-gated executor decides hold/start. What the brain executes (move /
//! shoot / loot) is the raid host's job — bots sit on the same character and
//! combat stacks as players (slice10/22/23).

pub mod atoms;
pub mod catalog;
pub mod planner;
pub mod session;
pub mod world;

use planner::{Executor, Plan, Planner, Step};
use world::{AtomTable, WorldState};

/// One bot's brain: current/desired world states, the planner, and the
/// priority-gated executor.
#[derive(Debug)]
pub struct AiBrain {
    pub atoms: AtomTable,
    pub current: WorldState,
    pub desired: WorldState,
    pub planner: Planner,
    pub executor: Executor,
    /// The goal the last replan's phase A selected (the exe picks the goal
    /// first, then hunts covering actions) — observable before action rule
    /// data lands.
    pub last_goal: Option<String>,
    plan: Plan,
    planned_at: u64,
}

impl AiBrain {
    pub fn new(planner: Planner, atoms: AtomTable) -> Self {
        let atom_count = atoms.len();
        Self {
            atoms,
            current: WorldState::new(atom_count),
            desired: WorldState::new(atom_count),
            planner,
            executor: Executor::default(),
            last_goal: None,
            plan: Plan::default(),
            planned_at: 0,
        }
    }

    /// Perception-side update: set/clear a current-world atom (the perception
    /// events — SeenPlayer/HearPlayer/... — arrive as atom changes from the
    /// bridge; the event→atom mapping is perception data, slice23 §7.5).
    pub fn set_current_atom(&mut self, name: &str, on: bool) {
        if let Some(id) = self.atoms.id(name) {
            if on {
                self.current.set(id);
            } else {
                self.current.clear(id);
            }
        }
    }

    /// Goal-side update: set/clear a desired-world atom.
    pub fn set_desired_atom(&mut self, name: &str, on: bool) {
        if let Some(id) = self.atoms.id(name) {
            if on {
                self.desired.set(id);
            } else {
                self.desired.clear(id);
            }
        }
    }

    /// Reset to a pristine brain state — the exe's `ResetWorldState` mutator
    /// (slice23 §7.1), used when a bot respawns.
    pub fn reset(&mut self) {
        self.current.reset();
        self.desired.reset();
        self.executor = Executor::default();
        self.last_goal = None;
        self.plan = Plan::default();
        self.planned_at = 0;
    }

    /// One brain tick: replan when the desired state went dirty since the
    /// last plan (the exe's version dirty check), then step the executor.
    pub fn tick(&mut self) -> Step {
        if self.desired.version() != self.planned_at {
            self.last_goal = self
                .planner
                .select_goal(&self.current, &self.desired)
                .map(|goal| goal.name.clone());
            if let Some(plan) = self.planner.generate_plan(&self.current, &self.desired) {
                self.plan = plan;
            }
            self.planned_at = self.desired.version();
        }
        self.executor.step(&self.plan, &self.planner.actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planner::{Action, Goal};

    fn fixture_planner() -> Planner {
        Planner {
            goals: vec![
                Goal { id: 1, name: "G_Attack".into(), priority: 5, atoms: vec![0, 1], negated: vec![] },
                Goal { id: 2, name: "G_Cover".into(), priority: 1, atoms: vec![2], negated: vec![] },
            ],
            actions: vec![
                Action { id: 10, name: "ShootAimedAtCurrentEnemy".into(), priority: 1, tier: 0, effects: vec![0, 1] },
                Action { id: 11, name: "SetMoveLunge".into(), priority: 2, tier: 1, effects: vec![0, 1] },
                Action { id: 12, name: "EQSQueryandMoveToCover".into(), priority: 3, tier: 0, effects: vec![2] },
            ],
        }
    }

    #[test]
    fn world_bitset_runs_and_unsatisfied() {
        let mut w = WorldState::new(13);
        w.set(0);
        w.set(1);
        w.set(2);
        w.set(5);
        assert_eq!(
            w.runs(),
            vec![
                world::RunEntry { atom: 0, count: 3 },
                world::RunEntry { atom: 5, count: 1 },
            ]
        );
        let mut desired = WorldState::new(13);
        desired.set(0);
        desired.set(1);
        desired.set(9);
        let unsat = w.unsatisfied(&desired);
        assert_eq!(unsat, vec![9]);
        // version bumps only on change
        let v = w.version();
        w.set(0);
        assert_eq!(w.version(), v);
    }

    #[test]
    fn planner_goal_regression_covers_required_atoms() {
        let planner = fixture_planner();
        let current = WorldState::new(13);
        let mut desired = WorldState::new(13);
        desired.set(0);
        desired.set(1);
        let plan = planner.generate_plan(&current, &desired).unwrap();
        // both goals' required atoms are {0,1}; the two covering actions sort
        // by effect score then id; chain is goal-first (reversed), next = tail
        assert!(plan.steps.contains(&10) && plan.steps.contains(&11));
        assert!(!plan.steps.contains(&12)); // 12 covers atom 2, not required
        // satisfied state -> no plan
        assert!(planner.generate_plan(&desired, &desired).is_none());
    }

    #[test]
    fn executor_priority_gate_holds_then_starts() {
        let planner = fixture_planner();
        let current = WorldState::new(13);
        let mut desired = WorldState::new(13);
        desired.set(0);
        desired.set(1);
        let plan = planner.generate_plan(&current, &desired).unwrap();
        let mut exec = Executor::default();
        let first = exec.step(&plan, &planner.actions);
        assert!(matches!(first, Step::Start(_)));
        // same plan again -> same tier -> hold (anti-flapping)
        let second = exec.step(&plan, &planner.actions);
        assert_eq!(second, Step::Hold);
        assert_eq!(exec.hold, 1);
        // empty plan -> idle
        assert_eq!(exec.step(&Plan::default(), &planner.actions), Step::Idle);
    }

    #[test]
    fn negated_atom_disqualifies_the_goal() {
        let planner = Planner {
            goals: vec![Goal {
                id: 1,
                name: "G_JustLoot".into(),
                priority: 0,
                atoms: vec![0],
                negated: vec![1],
            }],
            actions: vec![],
        };
        let current = WorldState::new(4);
        let mut desired = WorldState::new(4);
        desired.set(0);
        // atom 1 wanted => the negated goal is disqualified, no selection
        desired.set(1);
        assert!(planner.select_goal(&current, &desired).is_none());
        desired.clear(1);
        assert_eq!(planner.select_goal(&current, &desired).unwrap().name, "G_JustLoot");
    }

    #[test]
    fn brain_tick_replans_on_dirty_and_steps() {
        let mut brain = AiBrain::new(fixture_planner(), AtomTable::with_brain_atoms());
        // fixture goals/actions reference atom ids 0/1 — which the brain's
        // `Brain_*` table names HasToReload/ImIMoving; the planner works on
        // ids, names are just the vocabulary the bridge feeds it
        let id0 = brain.atoms.id("Brain_HasToReload").unwrap();
        let id1 = brain.atoms.id("Brain_ImIMoving").unwrap();
        brain.set_desired_atom("Brain_HasToReload", true);
        brain.set_desired_atom("Brain_ImIMoving", true);
        assert_eq!(id0, 0);
        assert_eq!(id1, 1);
        let step = brain.tick();
        assert!(matches!(step, Step::Start(_)), "expected a Start, got {:?}", step);
    }
}