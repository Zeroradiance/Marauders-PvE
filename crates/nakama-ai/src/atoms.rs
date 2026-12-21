//! The game's AI world-state atom vocabulary + event enum (slice23 §7.4-7.5).
//!
//! The atom keys are the game's `Brain_*` blackboard keys — each maps 1:1 to a
//! native GOAP condition (slice23 §7.1). `ERaidGOAPEvent` is the perception
//! vocabulary that drives world-state updates (set/clear atoms → dirty →
//! replan). The event→atom mapping itself is perception-side data; the brain
//! takes explicit atom updates and the mod/bridge feeds perception into it.

/// The 13 `Brain_*` world-state keys the exe's key table carries (slice23 §7.4).
pub const BRAIN_ATOMS: [&str; 13] = [
    "Brain_HasToReload",
    "Brain_ImIMoving",
    "Brain_IsAnotherPlayerCloserThenTarget",
    "Brain_IsCrouched",
    "Brain_IsEnemyAimingAtme",
    "Brain_IsEnemyNearCover",
    "Brain_IsHealthLow",
    "Brain_IsNearCover",
    "Brain_IsRunning",
    "Brain_StartGoalChoice",
    "Brain_HasEnemyLowAmmo",
    "Brain_HasEnemyLowHealth",
    "Brain_HasRecentlyBeenDamaged",
];

/// `ERaidGOAPEvent` (slice23 §7.5) — the perception-event vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoapEvent {
    None,
    SeenPlayer,
    HearPlayer,
    BeenDamaged,
    LostPlayer,
    FoundPlayer,
}