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

/// A party: a transient group that raids / matches together. Distinct from a
/// Nakama group (the persistent crew): a party exists for the session.
#[derive(Debug, Clone)]
pub struct Party {
    pub id: String,
    pub name: String,
    pub leader: String,
    pub members: Vec<String>,
}

#[derive(Default)]
struct PartyState {
    parties: HashMap<String, Party>,
    counter: AtomicU64,
}

/// Party registry: create / join / leave / disband. Leaving the leader
/// transfers leadership; an empty party is dropped.
#[derive(Default)]
pub struct PartyRegistry {
    state: Mutex<PartyState>,
}

impl PartyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create(&self, name: &str, leader: &str) -> Party {
        let mut s = self.state.lock().unwrap();
        let id = format!("party-{}", s.counter.fetch_add(1, Ordering::SeqCst));
        let party = Party {
            id: id.clone(),
            name: name.to_string(),
            leader: leader.to_string(),
            members: vec![leader.to_string()],
        };
        s.parties.insert(id, party.clone());
        party
    }

    pub fn join(&self, party: &str, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        match s.parties.get_mut(party) {
            Some(p) => {
                if p.members.iter().any(|u| u == user) {
                    return false;
                }
                p.members.push(user.to_string());
                true
            }
            None => false,
        }
    }

    pub fn leave(&self, party: &str, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        let Some(p) = s.parties.get_mut(party) else {
            return false;
        };
        if !p.members.iter().any(|u| u == user) {
            return false;
        }
        p.members.retain(|u| u != user);
        if p.members.is_empty() {
            s.parties.remove(party);
            return true;
        }
        if p.leader == user {
            p.leader = p.members[0].clone();
        }
        true
    }

    pub fn disband(&self, party: &str) -> bool {
        self.state.lock().unwrap().parties.remove(party).is_some()
    }

    pub fn get(&self, party: &str) -> Option<Party> {
        self.state.lock().unwrap().parties.get(party).cloned()
    }

    /// The party the user currently belongs to, if any.
    pub fn user_party(&self, user: &str) -> Option<Party> {
        self.state
            .lock()
            .unwrap()
            .parties
            .values()
            .find(|p| p.members.iter().any(|u| u == user))
            .cloned()
    }
}

/// MM ticket status — the Nakama-side subset of the client's
/// `EMatchMakingStatus` (slice3-matchmaking-flow-spec §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketStatus {
    Queued,
    Searching,
    Placing,
    Completed,
    Cancelled,
    TimedOut,
}

/// A matchmaking ticket: one player (optionally bound to a party) waiting for
/// a match. Slice3 §6.1 requires this lifecycle on the self-hosted backend.
#[derive(Debug, Clone)]
pub struct Ticket {
    pub id: String,
    pub user: String,
    pub party: Option<String>,
    pub mode: MatchMode,
    pub status: TicketStatus,
    pub match_id: Option<String>,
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
    tickets: HashMap<String, Ticket>,
    ticket_counter: AtomicU64,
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

    /// Drop a user from the queue and cancel their active tickets (game's
    /// cancel-MM); returns true if they were queued or had an active ticket.
    pub fn cancel(&self, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        let had = s.queue.iter().any(|e| e.user == user);
        s.queue.retain(|e| e.user != user);
        let mut had_ticket = false;
        for t in s.tickets.values_mut() {
            if t.user == user && matches!(t.status, TicketStatus::Queued | TicketStatus::Searching) {
                t.status = TicketStatus::Cancelled;
                had_ticket = true;
            }
        }
        had || had_ticket
    }

    /// Open (or reuse) an active matchmaking ticket for `user`, optionally
    /// bound to a party. Slice3 §6.1 ticket lifecycle, entry point.
    pub fn open_ticket(&self, user: &str, party: Option<String>, mode: MatchMode) -> Ticket {
        let mut s = self.state.lock().unwrap();
        if let Some(t) = s.tickets.values().find(|t| {
            t.user == user && matches!(t.status, TicketStatus::Queued | TicketStatus::Searching)
        }) {
            return t.clone();
        }
        let id = format!("mm-{}", s.ticket_counter.fetch_add(1, Ordering::SeqCst));
        let t = Ticket {
            id,
            user: user.to_string(),
            party,
            mode,
            status: TicketStatus::Searching,
            match_id: None,
        };
        s.tickets.insert(t.id.clone(), t.clone());
        t
    }

    /// The user's active ticket, if any.
    pub fn ticket(&self, user: &str) -> Option<Ticket> {
        self.state
            .lock()
            .unwrap()
            .tickets
            .values()
            .find(|t| {
                t.user == user && matches!(t.status, TicketStatus::Queued | TicketStatus::Searching)
            })
            .cloned()
    }

    /// Resolve a ticket into a match: Searching → Placing → Completed.
    /// Self-host semantics (slice3 §6): the party's members are matched as-is
    /// — friends party up and raid together, no global queue wait; a ticket
    /// without a party matches its holder solo. `members` is the roster to
    /// place. Returns the new match id.
    pub fn resolve_ticket(&self, ticket_id: &str, members: &[String]) -> Option<String> {
        let mut s = self.state.lock().unwrap();
        let t = s.tickets.get_mut(ticket_id)?;
        if !matches!(t.status, TicketStatus::Queued | TicketStatus::Searching) {
            return None;
        }
        t.status = TicketStatus::Placing;
        let id = self.registry.create(t.mode, members.len().max(1));
        for m in members {
            self.registry.join(&id, m);
        }
        t.status = TicketStatus::Completed;
        t.match_id = Some(id.clone());
        Some(id)
    }

    /// The ticket's recorded match, after resolution.
    pub fn ticket_match(&self, ticket_id: &str) -> Option<String> {
        self.state.lock().unwrap().tickets.get(ticket_id)?.match_id.clone()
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
    fn party_create_join_leave_leader_transfer() {
        let p = PartyRegistry::new();
        let party = p.create("raven squad", "a");
        assert!(p.join(&party.id, "b"));
        assert!(!p.join(&party.id, "b")); // duplicate join
        assert_eq!(p.user_party("b").unwrap().id, party.id);
        // leader leaves -> leadership transfers, party survives
        assert!(p.leave(&party.id, "a"));
        let left = p.get(&party.id).unwrap();
        assert_eq!(left.leader, "b");
        assert_eq!(left.members, vec!["b".to_string()]);
        // last member leaves -> party dropped
        assert!(p.leave(&party.id, "b"));
        assert!(p.get(&party.id).is_none());
        assert!(p.user_party("b").is_none());
    }

    #[test]
    fn ticket_lifecycle_resolve_and_cancel() {
        let reg = Arc::new(MatchRegistry::new());
        let mm = Matchmaker::new(reg.clone());
        let t = mm.open_ticket("a", Some("party-1".to_string()), MatchMode::PvE);
        assert_eq!(t.status, TicketStatus::Searching);
        // re-open reuses the active ticket, no duplicate
        assert_eq!(mm.open_ticket("a", None, MatchMode::PvE).id, t.id);
        let match_id = mm.resolve_ticket(&t.id, &["a".to_string(), "b".to_string()]).unwrap();
        let m = reg.get(&match_id).unwrap();
        assert_eq!(m.members.len(), 2);
        assert_eq!(mm.ticket_match(&t.id).as_deref(), Some(match_id.as_str()));
        // resolved ticket cannot resolve again
        assert!(mm.resolve_ticket(&t.id, &["a".to_string()]).is_none());
        // cancel marks an active ticket cancelled
        let t2 = mm.open_ticket("c", None, MatchMode::PvP);
        assert!(mm.cancel("c"));
        assert!(mm.ticket("c").is_none());
        let _ = t2;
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