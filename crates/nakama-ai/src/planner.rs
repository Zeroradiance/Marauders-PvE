//! The GOAP planner port (slice23 §3-5): a priority-ordered goal-regression
//! planner over the bitset world state — NOT A*/HTN (no open/closed set, no
//! heuristic, no frontier in the exe). The pipeline is: goal regression →
//! effect evaluation → sort by effect score → chain assembly (deduped by
//! priority, stored goal-first). `executeGOAP`'s action switch is
//! priority-gated (tier + hold counter) — the anti-flapping mechanism.
//!
//! Phase mapping (slice23 §3.3): A = goal regression over unsatisfied desired
//! atoms; B = effect coverage (any uncovered required atom rejects the action);
//! C = sort (introsort in the exe, key = effect score, tiebreak id); D = chain
//! assembly with priority dedupe, reversed so the plan is goal-first.

use crate::world::WorldState;

/// A goal: the desired-state atoms it wants and the atoms it must NOT be
/// wanted with (the `GoalFinishingConditions` polarity — a `Value=false`
/// condition demands its key cleared), with the priority the planner dedupes
/// by. The exe's goal table entries are 0x10 bytes with an atom id at +8; the
/// 55 `AIGoals` rows are the names.
#[derive(Debug, Clone)]
pub struct Goal {
    pub id: u32,
    pub name: String,
    pub priority: u16,
    pub atoms: Vec<u16>,
    pub negated: Vec<u16>,
}

/// A bot action: the atoms its effect set covers, its priority, and its tier
/// (what executeGOAP's priority gate compares against the controller's
/// current tier — no tier switch exists in the exe, MOD-AUDIT.md inc 3).
#[derive(Debug, Clone)]
pub struct Action {
    pub id: u32,
    pub name: String,
    pub priority: u16,
    pub tier: u8,
    /// World-state atoms the action sets (`true`) or clears (`false`) when
    /// it runs — coverage counts the set atoms, execution applies both.
    pub effects: Vec<(u16, bool)>,
    /// World-state keys the current world must already hold (polarity as in
    /// the effect table) for the action to be eligible.
    pub preconditions: Vec<(u16, bool)>,
}

/// A planned chain, stored goal-first (slice23 §3.2); `executeGOAP` takes the
/// tail as the next action.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub steps: Vec<u32>,
}

impl Plan {
    pub fn next(&self) -> Option<u32> {
        self.steps.last().copied()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Planner {
    pub goals: Vec<Goal>,
    pub actions: Vec<Action>,
}

impl Planner {
    /// Phase A alone — the goal-regression head (priority-deduped), or None
    /// when no goal matches. A goal is disqualified when any of its negated
    /// atoms is already in the desired state. This is the selection the brain
    /// exposes even before action coverage exists (the exe's executeGOAP also
    /// picks the goal first, then hunts covering actions).
    pub fn select_goal(&self, current: &WorldState, desired: &WorldState) -> Option<&Goal> {
        self.matched_goals(current, desired).into_iter().next()
    }

    /// Phase A — goal regression: goals matching an unsatisfied desired atom,
    /// deduped by priority (equal priorities collapse), negation-disqualified
    /// goals skipped.
    fn matched_goals(&self, current: &WorldState, desired: &WorldState) -> Vec<&Goal> {
        let unsat = current.unsatisfied(desired);
        let mut matched: Vec<&Goal> = Vec::new();
        for goal in &self.goals {
            let disqualified = goal.negated.iter().any(|a| desired.contains(*a));
            if !disqualified
                && goal.atoms.iter().any(|a| unsat.contains(a))
                && !matched.iter().any(|m| m.priority == goal.priority)
            {
                matched.push(goal);
            }
        }
        matched
    }

    /// The goal-regression plan for `current`/`desired`, or None when the
    /// desired state is already satisfied or no action covers the required
    /// atoms.
    pub fn generate_plan(&self, current: &WorldState, desired: &WorldState) -> Option<Plan> {
        let unsat = current.unsatisfied(desired);
        if unsat.is_empty() {
            return None;
        }
        let matched = self.matched_goals(current, desired);
        let mut required: Vec<u16> = Vec::new();
        for goal in matched {
            for atom in &goal.atoms {
                if !required.contains(atom) {
                    required.push(*atom);
                }
            }
        }
        if required.is_empty() {
            return None;
        }
        // Phase B — effect evaluation: an action is kept only if its effect
        // state covers every required atom (any uncovered atom rejects it).
        let mut scored: Vec<(i64, u32, usize)> = self
            .actions
            .iter()
            .enumerate()
            .filter_map(|(idx, action)| {
                let covered = required
                    .iter()
                    .filter(|r| action.effects.iter().any(|(atom, on)| *on && *atom == **r))
                    .count();
                let pre_ok = action.preconditions.iter().all(|(atom, on)| {
                    if *on {
                        current.contains(*atom)
                    } else {
                        !current.contains(*atom)
                    }
                });
                if covered < required.len() || !pre_ok {
                    return None;
                }
                Some((covered as i64, action.id, idx))
            })
            .collect();
        if scored.is_empty() {
            return None;
        }
        // Phase C — sort: effect score desc, tiebreak action id asc.
        scored.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
        // Phase D — chain assembly: dedupe by priority, store goal-first.
        let mut chain: Vec<u32> = Vec::new();
        let mut seen_priorities: Vec<u16> = Vec::new();
        for (_, id, idx) in scored {
            let priority = self.actions[idx].priority;
            if !seen_priorities.contains(&priority) {
                seen_priorities.push(priority);
                chain.push(id);
            }
        }
        chain.reverse();
        Some(Plan { steps: chain })
    }
}

/// The priority-gated action executor (slice23 §5): a newly planned action
/// only replaces the running one when its tier differs materially (not same
/// tier, not adjacent); otherwise the bot keeps doing what it's doing and the
/// hold counter accumulates.
#[derive(Debug, Clone)]
pub struct Executor {
    pub tier: u8,
    pub priority: u16,
    pub hold: u32,
    pub current: Option<u32>,
}

// The exe's tier starts unset (a sentinel that matches no action tier), so the
// first planned action always starts; zero would trip the same-tier hold rule.
impl Default for Executor {
    fn default() -> Self {
        Self { tier: u8::MAX, priority: u16::MAX, hold: 0, current: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Idle,
    Hold,
    Start(u32),
}

impl Executor {
    pub fn step(&mut self, plan: &Plan, actions: &[Action]) -> Step {
        let Some(next) = plan.next() else {
            self.hold = 0;
            return Step::Idle;
        };
        let Some(action) = actions.iter().find(|a| a.id == next) else {
            return Step::Idle;
        };
        let hold = if self.tier == action.tier {
            // same tier: hold when tier < 2, else hold iff priorities equal
            action.tier < 2 || self.priority == action.priority
        } else {
            // adjacent tiers hold (the exe's `(tier + action.tier) == 1`)
            (self.tier as i32 + action.tier as i32) == 1
        };
        if hold {
            self.hold += 1;
            return Step::Hold;
        }
        self.tier = action.tier;
        self.priority = action.priority;
        self.current = Some(action.id);
        self.hold = 0;
        Step::Start(action.id)
    }
}