//! nakama-match — match lifecycle + matchmaker for the Nakama Rust port.
//!
//! Mirrors Nakama's `match_registry.go` / `matchmaker.go` at the logic level: a
//! registry of live matches (the raids / PvP sessions) and a matchmaker that
//! pairs queued players into matches. This is what the dedicated-raid + PvP +
//! party flows ride on.
//!
//! In-memory for now; the live match hosting (headless UE raid) lands with the
//! game-integration phase.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    PvE,
    PvP,
}

#[derive(Debug, Clone)]
pub struct Match {
    pub id: String,
    pub mode: MatchMode,
    pub members: Vec<String>,
    pub max: usize,
    pub open: bool,
}

#[derive(Default)]
struct MatchState {
    matches: HashMap<String, Match>,
    counter: AtomicU64,
}

/// Registry of live matches.
#[derive(Default)]
pub struct MatchRegistry {
    state: Mutex<MatchState>,
}

impl MatchRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create(&self, mode: MatchMode, max: usize) -> String {
        let mut s = self.state.lock().unwrap();
        let id = format!("match-{}", s.counter.fetch_add(1, Ordering::SeqCst));
        s.matches.insert(
            id.clone(),
            Match { id: id.clone(), mode, members: vec![], max, open: true },
        );
        id
    }

    pub fn join(&self, id: &str, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        match s.matches.get_mut(id) {
            Some(m) if m.open && m.members.len() < m.max && !m.members.contains(&user.to_string()) => {
                m.members.push(user.to_string());
                if m.members.len() >= m.max {
                    m.open = false;
                }
                true
            }
            _ => false,
        }
    }

    pub fn leave(&self, id: &str, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        match s.matches.get_mut(id) {
            Some(m) => {
                let had = m.members.iter().any(|u| u == user);
                m.members.retain(|u| u != user);
                m.open = true;
                had
            }
            None => false,
        }
    }

    pub fn get(&self, id: &str) -> Option<Match> {
        self.state.lock().unwrap().matches.get(id).cloned()
    }

    pub fn list_open(&self) -> Vec<Match> {
        self.state
            .lock()
            .unwrap()
            .matches
            .values()
            .filter(|m| m.open)
            .cloned()
            .collect()
    }

    pub fn end(&self, id: &str) -> bool {
        self.state.lock().unwrap().matches.remove(id).is_some()
    }
}

/// A queued player waiting to be matched.
#[derive(Debug, Clone)]
pub struct QueueEntry {
    pub user: String,
    pub mode: MatchMode,
}

#[derive(Default)]
struct MatchmakerState {
    queue: Vec<QueueEntry>,
    region: Option<String>,
}

/// Matchmaker: queues players and pairs them into matches when the queue is big
/// enough for the requested mode.
#[derive(Default)]
pub struct Matchmaker {
    state: Mutex<MatchmakerState>,
    registry: Arc<MatchRegistry>,
}

impl Matchmaker {
    pub fn new(registry: Arc<MatchRegistry>) -> Self {
        Self { state: Mutex::new(MatchmakerState::default()), registry }
    }

    pub fn enqueue(&self, user: &str, mode: MatchMode) {
        self.state.lock().unwrap().queue.push(QueueEntry { user: user.to_string(), mode });
    }

    /// Drop a user from the queue (game's cancel-MM); returns true if they were queued.
    pub fn cancel(&self, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        let had = s.queue.iter().any(|e| e.user == user);
        s.queue.retain(|e| e.user != user);
        had
    }

    /// Solo queue: form a one-player match immediately (game's solo-MM).
    pub fn solo(&self, user: &str, mode: MatchMode) -> String {
        let id = self.registry.create(mode, 1);
        self.registry.join(&id, user);
        id
    }

    /// Active matchmaking region (game's SetActiveMMRegion); server-wide.
    pub fn set_region(&self, region: &str) {
        self.state.lock().unwrap().region = Some(region.to_string());
    }

    pub fn region(&self) -> Option<String> {
        self.state.lock().unwrap().region.clone()
    }

    /// Try to form a match from the queue. `min_players` is the threshold.
    /// Returns the new match id, or None if the queue is too small.
    pub fn try_match(&self, min_players: usize) -> Option<String> {
        let mut s = self.state.lock().unwrap();
        if s.queue.len() < min_players {
            return None;
        }
        // take the first `min_players` of the dominant mode
        let mode = s.queue[0].mode;
        let taken: Vec<QueueEntry> = {
            let mut picked = Vec::new();
            s.queue.retain(|e| {
                if picked.len() < min_players && e.mode == mode {
                    picked.push(e.clone());
                    false
                } else {
                    true
                }
            });
            picked
        };
        let id = self.registry.create(mode, taken.len());
        for e in &taken {
            self.registry.join(&id, &e.user);
        }
        Some(id)
    }

    pub fn queue_len(&self) -> usize {
        self.state.lock().unwrap().queue.len()
    }

    /// The registry this matchmaker pairs into (the server shares it).
    pub fn registry(&self) -> &MatchRegistry {
        &self.registry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_join_and_close_at_max() {
        let r = MatchRegistry::new();
        let id = r.create(MatchMode::PvP, 2);
        assert!(r.join(&id, "a"));
        assert!(r.join(&id, "b"));
        // full -> closed
        assert!(!r.join(&id, "c"));
        let m = r.get(&id).unwrap();
        assert!(!m.open);
        assert_eq!(m.members.len(), 2);
    }

    #[test]
    fn leave_reopens() {
        let r = MatchRegistry::new();
        let id = r.create(MatchMode::PvE, 2);
        r.join(&id, "a");
        r.join(&id, "b");
        assert!(r.leave(&id, "b"));
        assert!(r.get(&id).unwrap().open);
    }

    #[test]
    fn matchmaker_forms_match_at_threshold() {
        let reg = Arc::new(MatchRegistry::new());
        let mm = Matchmaker::new(reg);
        mm.enqueue("a", MatchMode::PvP);
        assert!(mm.try_match(2).is_none()); // too small
        mm.enqueue("b", MatchMode::PvP);
        let id = mm.try_match(2).unwrap();
        let m = mm.registry.get(&id).unwrap();
        assert_eq!(m.members.len(), 2);
        assert_eq!(mm.queue_len(), 0);
    }
}