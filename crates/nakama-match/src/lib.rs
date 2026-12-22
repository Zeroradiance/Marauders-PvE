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
use std::time::{SystemTime, UNIX_EPOCH};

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
    /// Whether the match is server-authoritative. The house hosts every match
    /// itself, so this stays true (a documented divergence from the oracle,
    /// whose matches can be relay/p2p non-authoritative).
    pub authoritative: bool,
    /// A free-form label, settable at create and matched by the list filters.
    pub label: String,
    /// Which side (team) a player faces on. Versus matches (PvP, workstream
    /// #16) place both rosters with opposing sides; PvE keeps it empty.
    pub sides: HashMap<String, u8>,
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
            Match {
                id: id.clone(),
                mode,
                members: vec![],
                max,
                open: true,
                authoritative: true,
                label: String::new(),
                sides: HashMap::new(),
            },
        );
        id
    }

    /// Record which side (team) a player faces on — versus matches place both
    /// rosters with opposing sides (PvP, workstream #16).
    pub fn assign_sides(&self, id: &str, sides: &HashMap<String, u8>) -> bool {
        let mut s = self.state.lock().unwrap();
        match s.matches.get_mut(id) {
            Some(m) => {
                m.sides.extend(sides.clone());
                true
            }
            None => false,
        }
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

    /// The oracle's `ListMatches` (`matchRegistry.ListMatches`), adapted to the
    /// house's match model: filter by the `authoritative` flag and `label`
    /// (when set), by member count within `[min_size, max_size]` (when set), and
    /// by a free-text `query` matched (case-insensitively) against the label,
    /// order by match id, and return the first `limit`. The oracle's ListMatches
    /// response carries no cursor, so this returns a plain page.
    pub fn list_matches(
        &self,
        limit: usize,
        authoritative: Option<bool>,
        label: Option<&str>,
        min_size: Option<usize>,
        max_size: Option<usize>,
        query: &str,
    ) -> Vec<Match> {
        let q = query.to_lowercase();
        let mut matches: Vec<Match> = self
            .state
            .lock()
            .unwrap()
            .matches
            .values()
            .filter(|m| authoritative.is_none_or(|a| m.authoritative == a))
            .filter(|m| label.is_none_or(|l| m.label == l))
            .filter(|m| {
                let size = m.members.len();
                min_size.is_none_or(|min| size >= min) && max_size.is_none_or(|max| size <= max)
            })
            .filter(|m| q.is_empty() || m.label.to_lowercase().contains(&q))
            .cloned()
            .collect();
        matches.sort_by(|a, b| a.id.cmp(&b.id));
        matches.truncate(limit);
        matches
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
    /// Whether the party still accepts members. The house has no close/join-
    /// limit mechanism, so this stays true (a documented divergence from the
    /// oracle, whose parties can be closed).
    pub open: bool,
    /// Whether the party is hidden from listings. Carried for wire-shape
    /// compatibility; the house does not gate listing on it.
    pub hidden: bool,
    /// The party's size cap. The house does not model party size limits, so
    /// this stays 0 (unset).
    pub max_size: usize,
    /// A free-form label, matched by the list query.
    pub label: String,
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
            open: true,
            hidden: false,
            max_size: 0,
            label: String::new(),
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

    /// The oracle's `PartyList` (`partyRegistry.PartyList`), adapted to the
    /// house's party model: filter by the `open` flag (when set) and by a
    /// free-text `query` matched (case-insensitively) against the party name or
    /// label, order by party id, and paginate with a keyset cursor (the id of
    /// the last party returned; the next page holds ids strictly greater). An
    /// unknown cursor simply matches no earlier parties, so it is not an error.
    /// Returns the page and the next cursor (empty when the page is the last).
    pub fn party_list(
        &self,
        limit: usize,
        open: Option<bool>,
        query: &str,
        cursor: &str,
    ) -> (Vec<Party>, String) {
        let q = query.to_lowercase();
        let mut parties: Vec<Party> = self
            .state
            .lock()
            .unwrap()
            .parties
            .values()
            .filter(|p| open.is_none_or(|o| p.open == o))
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.label.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        parties.sort_by(|a, b| a.id.cmp(&b.id));
        if !cursor.is_empty() {
            parties.retain(|p| p.id.as_str() > cursor);
        }
        let has_more = parties.len() > limit;
        let page: Vec<Party> = parties.into_iter().take(limit).collect();
        let next_cursor = if has_more {
            page.last().map(|p| p.id.clone()).unwrap_or_default()
        } else {
            String::new()
        };
        (page, next_cursor)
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
    /// Unix-second creation time, for the matchmaker stats' oldest-ticket time.
    pub create_time: i64,
}

#[derive(Default)]
struct MatchmakerState {
    region: Option<String>,
    tickets: HashMap<String, Ticket>,
    ticket_counter: AtomicU64,
}

/// Matchmaker: the ticket lifecycle (slice3 §6.1) — MM entry points open a
/// ticket per player/party and resolve it into a match. Self-host semantics:
/// parties match as-is, no global queue wait, so the exe's ticket vocabulary
/// (`EMatchMakingStatus` subset) is the only queue-like surface.
#[derive(Default)]
pub struct Matchmaker {
    state: Mutex<MatchmakerState>,
    registry: Arc<MatchRegistry>,
}

impl Matchmaker {
    pub fn new(registry: Arc<MatchRegistry>) -> Self {
        Self { state: Mutex::new(MatchmakerState::default()), registry }
    }

    /// Cancel the user's active tickets (the game's cancel-MM); returns true
    /// if they had one.
    pub fn cancel(&self, user: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        let mut had = false;
        for t in s.tickets.values_mut() {
            if t.user == user && matches!(t.status, TicketStatus::Queued | TicketStatus::Searching) {
                t.status = TicketStatus::Cancelled;
                had = true;
            }
        }
        had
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
            create_time: now_unix(),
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

    /// The other searching ticket this one could face (PvP, workstream #16):
    /// same mode, still Searching/Queued, a different user and a different
    /// party (solo tickets face any ticket). Deterministic: lowest ticket id
    /// first. `None` when nobody is searching — the caller keeps searching.
    pub fn find_opponent(&self, ticket_id: &str) -> Option<Ticket> {
        let s = self.state.lock().unwrap();
        let t = s.tickets.get(ticket_id)?;
        let mut best: Option<&Ticket> = None;
        for cand in s.tickets.values() {
            if cand.id == ticket_id || cand.user == t.user || cand.mode != t.mode {
                continue;
            }
            if !matches!(cand.status, TicketStatus::Queued | TicketStatus::Searching) {
                continue;
            }
            if let (Some(a), Some(b)) = (&t.party, &cand.party) {
                if a == b {
                    continue;
                }
            }
            if best.map(|b| cand.id < b.id).unwrap_or(true) {
                best = Some(cand);
            }
        }
        best.cloned()
    }

    /// Resolve two searching tickets into ONE versus match: both
    /// Searching→Placing→Completed, one match holding both rosters, sides 0
    /// and 1 (PvP, workstream #16). A stale or wrong-mode opponent leaves
    /// both tickets untouched, so the caller falls back to searching.
    pub fn pair_versus(
        &self,
        a: &str,
        members_a: &[String],
        b: &str,
        members_b: &[String],
    ) -> Option<String> {
        let mut s = self.state.lock().unwrap();
        let mode = {
            let ta = s.tickets.get(a)?;
            let tb = s.tickets.get(b)?;
            if ta.id == tb.id {
                return None;
            }
            if !matches!(ta.status, TicketStatus::Queued | TicketStatus::Searching) {
                return None;
            }
            if !matches!(tb.status, TicketStatus::Queued | TicketStatus::Searching) {
                return None;
            }
            if ta.mode != tb.mode {
                return None;
            }
            ta.mode
        };
        s.tickets.get_mut(a)?.status = TicketStatus::Placing;
        s.tickets.get_mut(b)?.status = TicketStatus::Placing;
        let total = members_a.len() + members_b.len();
        let id = self.registry.create(mode, total.max(1));
        for m in members_a {
            self.registry.join(&id, m);
        }
        for m in members_b {
            self.registry.join(&id, m);
        }
        let mut sides: HashMap<String, u8> = HashMap::new();
        for m in members_a {
            sides.insert(m.clone(), 0);
        }
        for m in members_b {
            sides.insert(m.clone(), 1);
        }
        self.registry.assign_sides(&id, &sides);
        let ta = s.tickets.get_mut(a)?;
        ta.status = TicketStatus::Completed;
        ta.match_id = Some(id.clone());
        let tb = s.tickets.get_mut(b)?;
        tb.status = TicketStatus::Completed;
        tb.match_id = Some(id.clone());
        Some(id)
    }

    /// Active matchmaking region (game's SetActiveMMRegion); server-wide.
    pub fn set_region(&self, region: &str) {
        self.state.lock().unwrap().region = Some(region.to_string());
    }

    pub fn region(&self) -> Option<String> {
        self.state.lock().unwrap().region.clone()
    }

    /// The registry this matchmaker pairs into (the server shares it).
    pub fn registry(&self) -> &MatchRegistry {
        &self.registry
    }

    /// The oracle's `GetMatchmakerStats` (`matchmaker.GetStats`), adapted to the
    /// house's ticket model: the count of tickets currently in the queue
    /// (Searching) and the creation time of the oldest of them. The oracle also
    /// reports per-match `completions`; the house tracks no completion stats, so
    /// that dimension is omitted (a documented divergence).
    pub fn get_stats(&self) -> MatchmakerStats {
        let s = self.state.lock().unwrap();
        let queued: Vec<&Ticket> = s
            .tickets
            .values()
            .filter(|t| matches!(t.status, TicketStatus::Queued | TicketStatus::Searching))
            .collect();
        MatchmakerStats {
            ticket_count: queued.len(),
            oldest_ticket_create_time: queued.iter().map(|t| t.create_time).min(),
        }
    }
}

/// The matchmaker stats the oracle's `GetMatchmakerStats` returns (ticket
/// count and oldest ticket creation time); the house omits the oracle's
/// per-match `completions` dimension, which it does not track.
#[derive(Debug, Clone, Default)]
pub struct MatchmakerStats {
    pub ticket_count: usize,
    pub oldest_ticket_create_time: Option<i64>,
}

/// Current unix seconds (the house's timestamp convention).
fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A raid host in the allocator pool — the self-hosted "GameLift shim" session
/// allocator (slice3 §6.3): the address MM places matches at. `capacity` is
/// the max players the host takes; an allocated host stays in use until
/// released (raid end). The pool is seeded from config (MARAUDERS_RAID_HOSTS);
/// a dedicated-host runner registers into it the same way a GameLift fleet
/// registers game servers.
#[derive(Debug, Clone)]
pub struct RaidHost {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub capacity: usize,
    pub in_use: bool,
}

#[derive(Default)]
struct RaidHostState {
    hosts: Vec<RaidHost>,
    counter: AtomicU64,
}

/// Pool of raid hosts MM allocates from. Deterministic: registration order,
/// first idle host with enough capacity wins.
#[derive(Default)]
pub struct RaidHostRegistry {
    state: Mutex<RaidHostState>,
}

impl RaidHostRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, host: &str, port: u16, capacity: usize) -> RaidHost {
        let mut s = self.state.lock().unwrap();
        let id = format!("raid-host-{}", s.counter.fetch_add(1, Ordering::SeqCst));
        let h = RaidHost { id: id.clone(), host: host.to_string(), port, capacity, in_use: false };
        s.hosts.push(h.clone());
        h
    }

    /// Seed the pool from a `host:port[:capacity],…` spec (config's
    /// MARAUDERS_RAID_HOSTS); default capacity 8. Malformed entries are
    /// skipped. Returns the number registered.
    pub fn register_spec(&self, spec: &str) -> usize {
        let mut n = 0;
        for entry in spec.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let mut parts = entry.split(':');
            let host = match parts.next() {
                Some(h) => h.trim().to_string(),
                None => continue,
            };
            let port = match parts.next().and_then(|p| p.parse::<u16>().ok()) {
                Some(p) => p,
                None => continue,
            };
            let capacity = parts.next().and_then(|c| c.parse::<usize>().ok()).unwrap_or(8);
            if host.is_empty() {
                continue;
            }
            self.register(&host, port, capacity);
            n += 1;
        }
        n
    }

    /// Allocate the first idle host with enough capacity for `members`; marks
    /// it in use. None when the pool can't fit — never a fake address.
    pub fn allocate(&self, members: usize) -> Option<RaidHost> {
        let mut s = self.state.lock().unwrap();
        let h = s.hosts.iter_mut().find(|h| !h.in_use && h.capacity >= members)?;
        h.in_use = true;
        Some(h.clone())
    }

    pub fn release(&self, id: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        match s.hosts.iter_mut().find(|h| h.id == id) {
            Some(h) => {
                h.in_use = false;
                true
            }
            None => false,
        }
    }

    pub fn get(&self, id: &str) -> Option<RaidHost> {
        self.state.lock().unwrap().hosts.iter().find(|h| h.id == id).cloned()
    }

    pub fn list(&self) -> Vec<RaidHost> {
        self.state.lock().unwrap().hosts.clone()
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
    fn party_list_filters_orders_and_paginates() {
        let p = PartyRegistry::new();
        let a = p.create("alpha", "ua");
        let b = p.create("bravo", "ub");
        let c = p.create("charlie", "uc");
        // No filter: all three, ordered by id, limit 2 -> first two + a cursor.
        let (page, cursor) = p.party_list(2, None, "", "");
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].id, a.id);
        assert_eq!(page[1].id, b.id);
        assert!(!cursor.is_empty());
        // Follow the cursor -> the third.
        let (page, cursor) = p.party_list(2, None, "", &cursor);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, c.id);
        assert_eq!(cursor, "");
        // Query matches name (case-insensitive) and label.
        let (page, _) = p.party_list(10, None, "BRA", "");
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, b.id);
        // The open filter: all house parties are open, so open=true matches all,
        // open=false matches none.
        let (page, _) = p.party_list(10, Some(true), "", "");
        assert_eq!(page.len(), 3);
        let (page, _) = p.party_list(10, Some(false), "", "");
        assert_eq!(page.len(), 0);
    }

    #[test]
    fn list_matches_filters_and_limits() {
        let r = MatchRegistry::new();
        let a = r.create(MatchMode::PvE, 4);
        r.create(MatchMode::PvP, 2);
        r.join(&a, "x");
        // No filters: both, ordered by id.
        let listed = r.list_matches(10, None, None, None, None, "");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, a);
        // Size filter: a has 1 member, b has 0.
        let listed = r.list_matches(10, None, None, Some(1), None, "");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, a);
        // Authoritative filter: house matches are all authoritative.
        let listed = r.list_matches(10, Some(true), None, None, None, "");
        assert_eq!(listed.len(), 2);
        let listed = r.list_matches(10, Some(false), None, None, None, "");
        assert_eq!(listed.len(), 0);
        // Limit truncates.
        let listed = r.list_matches(1, None, None, None, None, "");
        assert_eq!(listed.len(), 1);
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
    fn matchmaker_stats_counts_queued_tickets() {
        let reg = Arc::new(MatchRegistry::new());
        let mm = Matchmaker::new(reg.clone());
        // Empty matchmaker: zero queued tickets, no oldest time.
        let stats = mm.get_stats();
        assert_eq!(stats.ticket_count, 0);
        assert_eq!(stats.oldest_ticket_create_time, None);
        // Two searching tickets are counted.
        mm.open_ticket("a", None, MatchMode::PvE);
        mm.open_ticket("b", None, MatchMode::PvE);
        let stats = mm.get_stats();
        assert_eq!(stats.ticket_count, 2);
        assert!(stats.oldest_ticket_create_time.unwrap() > 0);
        // Resolving one takes it out of the queue count.
        let t = mm.ticket("a").unwrap();
        mm.resolve_ticket(&t.id, &["a".to_string()]).unwrap();
        let stats = mm.get_stats();
        assert_eq!(stats.ticket_count, 1);
    }

    #[test]
    fn versus_pairing_faces_two_parties_with_opposing_sides() {
        let reg = Arc::new(MatchRegistry::new());
        let mm = Matchmaker::new(reg.clone());
        let a = mm.open_ticket("ha", Some("party-a".to_string()), MatchMode::PvP);
        let b = mm.open_ticket("hb", Some("party-b".to_string()), MatchMode::PvP);
        // a same-party ticket is not an opponent for a; b is
        let c = mm.open_ticket("hc", Some("party-a".to_string()), MatchMode::PvP);
        assert_eq!(mm.find_opponent(&a.id).unwrap().id, b.id);
        let id = mm
            .pair_versus(&a.id, &["ha".to_string()], &b.id, &["hb".to_string()])
            .unwrap();
        let m = reg.get(&id).unwrap();
        assert_eq!(m.members.len(), 2);
        assert_eq!(m.sides.get("ha").copied(), Some(0));
        assert_eq!(m.sides.get("hb").copied(), Some(1));
        assert_eq!(mm.ticket_match(&a.id).as_deref(), Some(id.as_str()));
        assert_eq!(mm.ticket_match(&b.id).as_deref(), Some(id.as_str()));
        // both tickets completed: nobody is searching anymore
        assert!(mm.find_opponent(&a.id).is_none());
        let _ = c;
    }

    #[test]
    fn raid_host_registry_allocate_capacity_release() {
        let r = RaidHostRegistry::new();
        // malformed entries skipped; bare host:port gets default capacity 8
        assert_eq!(r.register_spec("10.0.0.1:7777:2, 10.0.0.2:7777 ,bogus,10.0.0.3:notaport"), 2);
        let h1 = r.allocate(2).unwrap();
        assert_eq!(h1.host, "10.0.0.1");
        assert_eq!(h1.port, 7777);
        // in-use hosts are skipped; 10.0.0.2 has default capacity so it fits
        let h2 = r.allocate(1).unwrap();
        assert_eq!(h2.host, "10.0.0.2");
        // pool exhausted -> None, never a fake address
        assert!(r.allocate(1).is_none());
        // release returns it to the pool
        assert!(r.release(&h1.id));
        assert_eq!(r.allocate(2).unwrap().host, "10.0.0.1");
        assert!(!r.release("raid-host-99"));
        assert_eq!(r.list().len(), 2);
    }
}