//! The friend store — the port of the oracle's `core_friend.go` persistence
//! layer (`AddFriends`/`addFriend`, `DeleteFriends`/`deleteFriend`,
//! `BlockFriends`/`blockFriend`, `ListFriends`, `ListFriendsOfFriends`) that
//! the native `api_friend.go` surface sits on. The older, simpler friendship
//! sets on `CoreService` (the one the game-RPC handlers use) stay as they are;
//! this is the oracle-faithful store the native surface talks to, in the same
//! mold as the purchase / subscription / tournament / leaderboard /
//! notification stores.
//!
//! The oracle's `user_edge` table models every relationship as a pair of
//! directed edges keyed `(source_id, destination_id)` with a state:
//! - `0` friend (both directions accepted),
//! - `1` outgoing request (source asked the destination),
//! - `2` incoming request (the reverse edge of someone else's outgoing one),
//! - `3` block.
//!
//! Each edge carries a `position` (the oracle's creation-timestamp nanos) used
//! for stable ordering within a state, an `update_time`, and JSON `metadata`.
//!
//! Ported faithfully:
//! - `add`: the per-id block guard (a user who blocked someone never re-adds
//!   them and gets no notification), the accept branch (a pending pair —
//!   `(friend→user, 1)` + `(user→friend, 2)` — flips both edges to state 0
//!   and merges the caller's metadata into the caller's own edge), and the
//!   insert branch (new request pair at state 1/2, guarded on the target
//!   existing and the target not having blocked the caller; re-adding an
//!   existing relationship is a silent no-op with no notification, the
//!   oracle's `sql.ErrNoRows` path),
//! - `delete`: the oracle's row-count switch — removing the caller's edge
//!   only (the reverse was a block, state 3) is an unblock with no
//!   notification; removing both is a friend removal that notifies the
//!   removed side,
//! - `block`: flip the caller's edge to state 3 (inserting one when absent,
//!   guarded on the target existing), then drop the reverse edge unless it is
//!   already a block,
//! - `list`: `ORDER BY state ASC, position ASC` with the limit+1 overflow
//!   cursor `{state, position}` and the cursor/filter-mismatch invalidation
//!   (a cursor whose state differs from the list's state filter is invalid),
//! - `friends_of_friends`: state-0 friends first, then their state-0 edges
//!   excluding the caller and the caller's own friends, `ORDER BY source_id,
//!   destination_id` with the `{source_id, destination_id}` overflow cursor;
//!   an empty candidate set returns an empty page with no cursor,
//! - the friend notification triples (code/subject) the oracle's core builds:
//!   `FriendRequest` (-2) "<username> wants to add you as a friend",
//!   `FriendAccept` (-3) "<username> accepted your friend request",
//!   `FriendRemove` (-9) "<username> removed you as a friend".
//!
//! Documented divergences from the oracle:
//! - `position` is a monotonic per-store sequence rather than wall-clock
//!   nanos; it is strictly increasing, so the `(state, position)` ordering the
//!   oracle's queries and cursors rely on holds exactly;
//! - cursors are base64url(JSON) rather than gob-encoded;
//! - the oracle's `edge_count` column on `users` (a console-facing denormalized
//!   counter) is not modelled — the house has no console friend view;
//! - `add`/`block` take an `exists` closure because the oracle checks user
//!   existence inside its SQL (`EXISTS users WHERE id = ...`); the house keeps
//!   user records in the auth service, so the surface passes a lookup in. A
//!   non-existent target behaves exactly like the oracle's guarded insert: the
//!   relationship is silently not created and no notification is sent;
//! - the oracle's realtime fan-out (tracker presence untrack on block, message
//!   router envelopes) stays with the message router / game-RPC handlers; the
//!   returned `PendingFriendNotification` list is the persistence half the
//!   surface hands to the notification store;
//! - user existence/lookup failures on listings (the oracle's inner join drops
//!   edges whose destination account was deleted) are the surface's job: skip
//!   those rows, as the oracle does.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::wallet::{b64url_decode, b64url_encode};

/// Edge states (the oracle's `user_edge.state`).
pub const EDGE_STATE_FRIEND: i32 = 0;
pub const EDGE_STATE_REQUEST_OUT: i32 = 1;
pub const EDGE_STATE_REQUEST_IN: i32 = 2;
pub const EDGE_STATE_BLOCK: i32 = 3;

/// The friend notification codes (the oracle's `core_notification.go` consts).
pub const NOTIF_FRIEND_REQUEST: i32 = -2;
pub const NOTIF_FRIEND_ACCEPT: i32 = -3;
pub const NOTIF_FRIEND_REMOVE: i32 = -9;

/// One `user_edge` row as the surface sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendEdge {
    pub source: String,
    pub destination: String,
    pub state: i32,
    pub position: i64,
    pub update_time: i64,
    /// The edge's JSON metadata document (`{}` when unset).
    pub metadata: String,
}

/// A friend-list / friends-of-friends page before the user-object join.
#[derive(Debug, Clone)]
pub struct FriendListPage {
    /// The caller's edges, `ORDER BY state ASC, position ASC`, capped at the
    /// requested limit (the overflow row only feeds the cursor).
    pub edges: Vec<FriendEdge>,
    /// Empty when the page did not overflow.
    pub cursor: String,
}

/// One friends-of-friends pair before the user-object join.
#[derive(Debug, Clone)]
pub struct FriendOfFriendPair {
    /// The mutual friend whose edge led here (`source_id`).
    pub referrer: String,
    /// The friend-of-friend (`destination_id`).
    pub user_id: String,
}

/// A friends-of-friends page before the user-object join.
#[derive(Debug, Clone)]
pub struct FriendsOfFriendsPage {
    pub pairs: Vec<FriendOfFriendPair>,
    /// Empty when the page did not overflow.
    pub cursor: String,
}

/// A notification the surface should persist through the notification store
/// after a successful add/delete (the oracle's `notificationToSend` map).
#[derive(Debug, Clone)]
pub struct PendingFriendNotification {
    /// The recipient of the notification.
    pub to: String,
    pub code: i32,
    /// The oracle's subject template with the caller's username filled in.
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FriendError {
    InvalidCursor,
}

impl fmt::Display for FriendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FriendError::InvalidCursor => write!(f, "Cursor is invalid."),
        }
    }
}

/// The oracle's `edgeListCursor`.
#[derive(Serialize, Deserialize)]
struct EdgeCursor {
    state: i64,
    position: i64,
}

/// The oracle's `friendsOfFriendsListCursor`.
#[derive(Serialize, Deserialize)]
struct FoFCursor {
    source_id: String,
    destination_id: String,
}

#[derive(Default)]
struct FriendState {
    /// `(source_id, destination_id)` → edge.
    edges: HashMap<(String, String), FriendEdge>,
    /// Monotonic position source (divergence: not wall-clock nanos).
    seq: i64,
}

impl FriendState {
    fn edge(&self, source: &str, destination: &str) -> Option<&FriendEdge> {
        self.edges.get(&(source.to_string(), destination.to_string()))
    }
}

#[derive(Default)]
pub struct FriendStore {
    state: Mutex<FriendState>,
}

impl FriendStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The core `AddFriends` loop: per unique id, honour the caller's block
    /// guard, run the accept-or-insert `addFriend` mechanics, and collect the
    /// notifications the oracle would send. `metadata` is the caller's JSON
    /// document (`{}` when absent); `exists` checks that a target user record
    /// is present (the oracle's in-SQL guard).
    pub fn add(
        &self,
        user: &str,
        ids: &[String],
        metadata: &str,
        username: &str,
        now: i64,
        exists: &dyn Fn(&str) -> bool,
    ) -> Vec<PendingFriendNotification> {
        let mut s = self.state.lock().unwrap();
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            // A user who blocked someone never re-adds them (the oracle's
            // block-state pre-check in the AddFriends transaction).
            if s.edge(user, id).map(|e| e.state) == Some(EDGE_STATE_BLOCK) {
                continue;
            }
            // The accept branch: a pending pair flips both edges to state 0;
            // the caller's metadata merges into the caller's own edge.
            let fwd_pending = s.edge(user, id).map(|e| e.state) == Some(EDGE_STATE_REQUEST_IN);
            let rev_pending = s.edge(id, user).map(|e| e.state) == Some(EDGE_STATE_REQUEST_OUT);
            if fwd_pending && rev_pending {
                if let Some(e) = s.edges.get_mut(&(user.to_string(), id.clone())) {
                    e.state = EDGE_STATE_FRIEND;
                    e.update_time = now;
                    e.metadata = merge_json(&e.metadata, metadata);
                }
                if let Some(e) = s.edges.get_mut(&(id.clone(), user.to_string())) {
                    e.state = EDGE_STATE_FRIEND;
                    e.update_time = now;
                }
                out.push(PendingFriendNotification {
                    to: id.clone(),
                    code: NOTIF_FRIEND_ACCEPT,
                    subject: format!("{username} accepted your friend request"),
                });
                continue;
            }
            // The insert branch: guarded on the target existing and the target
            // not having blocked the caller (the oracle's INSERT WHERE
            // EXISTS / NOT EXISTS pair); an existing relationship is a silent
            // no-op (the oracle's sql.ErrNoRows path sends no notification).
            if !exists(id) {
                continue;
            }
            if s.edge(id, user).map(|e| e.state) == Some(EDGE_STATE_BLOCK) {
                continue;
            }
            let mut created = false;
            if !s.edges.contains_key(&(user.to_string(), id.clone())) {
                s.seq += 1;
                let position = s.seq;
                s.edges.insert(
                    (user.to_string(), id.clone()),
                    FriendEdge {
                        source: user.to_string(),
                        destination: id.clone(),
                        state: EDGE_STATE_REQUEST_OUT,
                        position,
                        update_time: now,
                        metadata: metadata.to_string(),
                    },
                );
                created = true;
            }
            if !s.edges.contains_key(&(id.clone(), user.to_string())) {
                let position = s.seq;
                s.edges.insert(
                    (id.clone(), user.to_string()),
                    FriendEdge {
                        source: id.clone(),
                        destination: user.to_string(),
                        state: EDGE_STATE_REQUEST_IN,
                        position,
                        update_time: now,
                        metadata: "{}".to_string(),
                    },
                );
                created = true;
            }
            if created {
                out.push(PendingFriendNotification {
                    to: id.clone(),
                    code: NOTIF_FRIEND_REQUEST,
                    subject: format!("{username} wants to add you as a friend"),
                });
            }
        }
        out
    }

    /// The core `DeleteFriends` loop: remove the caller's edge whatever its
    /// state, plus the reverse edge unless it is a block. Both rows going is a
    /// removal that notifies; only the caller's edge going is an unblock that
    /// does not.
    pub fn delete(
        &self,
        user: &str,
        ids: &[String],
        username: &str,
    ) -> Vec<PendingFriendNotification> {
        let mut s = self.state.lock().unwrap();
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            let mut deleted = 0usize;
            if s.edges.remove(&(user.to_string(), id.clone())).is_some() {
                deleted += 1;
            }
            if s.edge(id, user).map(|e| e.state) != Some(EDGE_STATE_BLOCK)
                && s.edges.remove(&(id.clone(), user.to_string())).is_some()
            {
                deleted += 1;
            }
            if deleted == 2 {
                out.push(PendingFriendNotification {
                    to: id.clone(),
                    code: NOTIF_FRIEND_REMOVE,
                    subject: format!("{username} removed you as a friend"),
                });
            }
        }
        out
    }

    /// The core `BlockFriends` loop: flip the caller's edge to a block
    /// (inserting one when absent, guarded on the target existing), then drop
    /// the reverse edge unless it is already a block. No notifications.
    pub fn block(
        &self,
        user: &str,
        ids: &[String],
        now: i64,
        exists: &dyn Fn(&str) -> bool,
    ) {
        let mut s = self.state.lock().unwrap();
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            match s.edges.get_mut(&(user.to_string(), id.clone())) {
                Some(e) => {
                    e.state = EDGE_STATE_BLOCK;
                    e.update_time = now;
                }
                None => {
                    if !exists(id) {
                        continue;
                    }
                    s.seq += 1;
                    let position = s.seq;
                    s.edges.insert(
                        (user.to_string(), id.clone()),
                        FriendEdge {
                            source: user.to_string(),
                            destination: id.clone(),
                            state: EDGE_STATE_BLOCK,
                            position,
                            update_time: now,
                            metadata: "{}".to_string(),
                        },
                    );
                }
            }
            // Delete the opposite relationship unless the target already
            // blocked the caller (the oracle's state != 3 guard).
            if s.edge(id, user).map(|e| e.state) != Some(EDGE_STATE_BLOCK) {
                s.edges.remove(&(id.clone(), user.to_string()));
            }
        }
    }

    /// `ListFriends`: the caller's edges after the cursor, `ORDER BY state ASC,
    /// position ASC`, with the limit+1 overflow cursor. `state` filters to one
    /// edge state; a cursor minted under a different state filter is invalid,
    /// as the oracle's cursor/filter-mismatch check demands.
    pub fn list(
        &self,
        user: &str,
        limit: usize,
        state: Option<i32>,
        cursor: &str,
    ) -> Result<FriendListPage, FriendError> {
        let s = self.state.lock().unwrap();
        let mut cur_state: Option<i64> = None;
        let mut cur_position: Option<i64> = None;
        if !cursor.is_empty() {
            let raw = b64url_decode(cursor).ok_or(FriendError::InvalidCursor)?;
            let c: EdgeCursor = serde_json::from_slice(&raw).map_err(|_| FriendError::InvalidCursor)?;
            // The oracle: cursor and filter mismatch (an old cursor sent with
            // a changed state filter) is invalid.
            if let Some(f) = state {
                if f as i64 != c.state {
                    return Err(FriendError::InvalidCursor);
                }
            }
            cur_state = Some(c.state);
            cur_position = Some(c.position);
        }
        let mut rows: Vec<FriendEdge> = s
            .edges
            .values()
            .filter(|e| e.source == user)
            .filter(|e| state.map(|f| e.state == f).unwrap_or(true))
            .cloned()
            .collect();
        // Stable (state, position) ordering with an input-order-independent
        // tiebreak is unnecessary: position is a monotonic unique sequence.
        rows.sort_by_key(|e| (e.state, e.position));
        if let (Some(cs), Some(cp)) = (cur_state, cur_position) {
            rows.retain(|e| (e.state as i64, e.position) >= (cs, cp));
        }
        let mut page = FriendListPage { edges: Vec::new(), cursor: String::new() };
        for (i, e) in rows.iter().enumerate() {
            if i >= limit {
                page.cursor = b64url_encode(
                    &serde_json::to_vec(&EdgeCursor { state: e.state as i64, position: e.position })
                        .unwrap(),
                );
                break;
            }
            page.edges.push(e.clone());
        }
        Ok(page)
    }

    /// `ListFriendsOfFriends`: the state-0 edges of the caller's state-0
    /// friends, excluding the caller and the caller's own friends, `ORDER BY
    /// source_id, destination_id`, with the `{source_id, destination_id}`
    /// overflow cursor. An empty candidate set is an empty page with no
    /// cursor, as the oracle's early returns do.
    pub fn friends_of_friends(
        &self,
        user: &str,
        limit: usize,
        cursor: &str,
    ) -> Result<FriendsOfFriendsPage, FriendError> {
        let s = self.state.lock().unwrap();
        let mut cur_source: Option<String> = None;
        let mut cur_dest: Option<String> = None;
        if !cursor.is_empty() {
            let raw = b64url_decode(cursor).ok_or(FriendError::InvalidCursor)?;
            let c: FoFCursor = serde_json::from_slice(&raw).map_err(|_| FriendError::InvalidCursor)?;
            cur_source = Some(c.source_id);
            cur_dest = Some(c.destination_id);
        }
        // The caller's friends (state-0 destinations), sorted for determinism
        // (the oracle's ANY() probe has no ordering of its own).
        let mut friends: Vec<String> = s
            .edges
            .values()
            .filter(|e| e.source == user && e.state == EDGE_STATE_FRIEND)
            .map(|e| e.destination.clone())
            .collect();
        friends.sort();
        if friends.is_empty() {
            return Ok(FriendsOfFriendsPage { pairs: Vec::new(), cursor: String::new() });
        }
        let friend_set: std::collections::HashSet<&String> = friends.iter().collect();
        let mut candidates: Vec<(String, String)> = s
            .edges
            .values()
            .filter(|e| e.state == EDGE_STATE_FRIEND)
            .filter(|e| friend_set.contains(&e.source))
            .filter(|e| e.destination != user)
            .filter(|e| !friend_set.contains(&e.destination))
            .map(|e| (e.source.clone(), e.destination.clone()))
            .collect();
        candidates.sort();
        if let (Some(cs), Some(cd)) = (&cur_source, &cur_dest) {
            candidates.retain(|(src, dst)| (src.as_str(), dst.as_str()) >= (cs.as_str(), cd.as_str()));
        }
        let mut page = FriendsOfFriendsPage { pairs: Vec::new(), cursor: String::new() };
        for (i, (src, dst)) in candidates.iter().enumerate() {
            if i >= limit {
                page.cursor = b64url_encode(
                    &serde_json::to_vec(&FoFCursor {
                        source_id: src.clone(),
                        destination_id: dst.clone(),
                    })
                    .unwrap(),
                );
                break;
            }
            page.pairs.push(FriendOfFriendPair { referrer: src.clone(), user_id: dst.clone() });
        }
        Ok(page)
    }
}

/// The oracle's `metadata || $3::JSONB` merge: a top-level key-wise extend
/// where the incoming document wins. Unparseable documents keep the stored
/// one (the house's metadata is always a JSON object document).
fn merge_json(stored: &str, incoming: &str) -> String {
    if incoming.is_empty() || incoming == "{}" {
        return stored.to_string();
    }
    match (
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(stored),
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(incoming),
    ) {
        (Ok(mut base), Ok(extra)) => {
            for (k, v) in extra {
                base.insert(k, v);
            }
            serde_json::Value::Object(base).to_string()
        }
        _ => stored.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> FriendStore {
        FriendStore::new()
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// exists = {a, b, c} exist, d does not.
    fn exists(id: &str) -> bool {
        matches!(id, "a" | "b" | "c")
    }

    #[test]
    fn add_request_then_accept_flow() {
        let s = store();
        // a adds b: a pending request pair, one notification.
        let notes = s.add("a", &ids(&["b"]), "{}", "alice", 100, &exists);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].to, "b");
        assert_eq!(notes[0].code, NOTIF_FRIEND_REQUEST);
        assert_eq!(notes[0].subject, "alice wants to add you as a friend");
        // b lists: one incoming request edge (state 2), a sees state 1.
        let b_list = s.list("b", 10, None, "").unwrap();
        assert_eq!(b_list.edges.len(), 1);
        assert_eq!(b_list.edges[0].state, EDGE_STATE_REQUEST_IN);
        let a_list = s.list("a", 10, None, "").unwrap();
        assert_eq!(a_list.edges[0].state, EDGE_STATE_REQUEST_OUT);
        // b accepts: both edges flip to state 0, b gets the accept notice.
        let notes = s.add("b", &ids(&["a"]), "{}", "bob", 200, &exists);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].code, NOTIF_FRIEND_ACCEPT);
        assert_eq!(notes[0].subject, "bob accepted your friend request");
        let a_list = s.list("a", 10, None, "").unwrap();
        assert_eq!(a_list.edges[0].state, EDGE_STATE_FRIEND);
        let b_list = s.list("b", 10, None, "").unwrap();
        assert_eq!(b_list.edges[0].state, EDGE_STATE_FRIEND);
        // Re-adding an existing friend is a silent no-op.
        let notes = s.add("a", &ids(&["b"]), "{}", "alice", 300, &exists);
        assert!(notes.is_empty());
    }

    #[test]
    fn add_blocked_either_way_is_silent() {
        let s = store();
        // a blocks b, then tries to add b: no edge change, no notification.
        s.block("a", &ids(&["b"]), 100, &exists);
        let notes = s.add("a", &ids(&["b"]), "{}", "alice", 200, &exists);
        assert!(notes.is_empty());
        assert_eq!(s.list("a", 10, None, "").unwrap().edges[0].state, EDGE_STATE_BLOCK);
        // b tries to add a: the oracle's insert guard is on the TARGET having
        // blocked the caller (edge a→b state 3), so b's add is silently
        // skipped — b gets no edge and no notification.
        let notes = s.add("b", &ids(&["a"]), "{}", "bob", 300, &exists);
        assert!(notes.is_empty());
        assert_eq!(s.list("b", 10, None, "").unwrap().edges.len(), 0);
        // A non-existent target is silently skipped too.
        let notes = s.add("a", &ids(&["d"]), "{}", "alice", 400, &exists);
        assert!(notes.is_empty());
    }

    #[test]
    fn delete_full_friend_notifies_unblock_does_not() {
        let s = store();
        s.add("a", &ids(&["b"]), "{}", "alice", 100, &exists);
        s.add("b", &ids(&["a"]), "{}", "bob", 200, &exists); // accept
        // a deletes b: both edges go → removal notification to b.
        let notes = s.delete("a", &ids(&["b"]), "alice");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].code, NOTIF_FRIEND_REMOVE);
        assert_eq!(notes[0].subject, "alice removed you as a friend");
        assert!(s.list("b", 10, None, "").unwrap().edges.is_empty());
        // a blocks c, then "deletes" c: only a's own edge goes (the reverse is
        // the block) → no notification (the unblock case).
        s.block("a", &ids(&["c"]), 300, &exists);
        let notes = s.delete("a", &ids(&["c"]), "alice");
        assert!(notes.is_empty());
        assert!(s.list("a", 10, None, "").unwrap().edges.is_empty());
        // Deleting a non-existent relationship is a silent no-op.
        let notes = s.delete("a", &ids(&["b"]), "alice");
        assert!(notes.is_empty());
    }

    #[test]
    fn list_pages_by_state_then_position_with_cursor() {
        let s = store();
        // a—b, a—c, a—d friends (the targets accept), plus two block edges.
        s.add("a", &ids(&["b"]), "{}", "alice", 100, &|_| true);
        s.add("b", &ids(&["a"]), "{}", "bee", 101, &|_| true);
        s.add("a", &ids(&["c"]), "{}", "alice", 110, &|_| true);
        s.add("c", &ids(&["a"]), "{}", "cee", 111, &|_| true);
        s.add("a", &ids(&["d"]), "{}", "alice", 120, &|_| true);
        s.add("d", &ids(&["a"]), "{}", "dee", 121, &|_| true);
        s.block("a", &ids(&["e"]), 400, &|_| true);
        s.block("a", &ids(&["f"]), 401, &|_| true);
        // No filter: state 0 edges first (positions 1..3), then the blocks.
        let page = s.list("a", 10, None, "").unwrap();
        assert_eq!(page.edges.len(), 5);
        assert!(page.edges[..3].iter().all(|e| e.state == EDGE_STATE_FRIEND));
        assert_eq!(page.edges[3].state, EDGE_STATE_BLOCK);
        assert!(page.cursor.is_empty());
        // Limit 2: first page carries a cursor pointing at the overflow row.
        let page = s.list("a", 2, None, "").unwrap();
        assert_eq!(page.edges.len(), 2);
        assert!(!page.cursor.is_empty());
        let page2 = s.list("a", 2, None, &page.cursor).unwrap();
        assert_eq!(page2.edges.len(), 2);
        assert_eq!(page2.edges[0].state, EDGE_STATE_FRIEND);
        assert_eq!(page2.edges[1].state, EDGE_STATE_BLOCK);
        // State filter: only the block edges; limit 1 overflows onto the
        // second block, whose cursor a FRIEND-filtered list rejects.
        let page = s.list("a", 1, Some(EDGE_STATE_BLOCK), "").unwrap();
        assert_eq!(page.edges.len(), 1);
        assert!(!page.cursor.is_empty());
        let err = s.list("a", 10, Some(EDGE_STATE_FRIEND), &page.cursor);
        assert_eq!(err.unwrap_err(), FriendError::InvalidCursor);
        // Malformed cursor is invalid.
        assert_eq!(
            s.list("a", 10, None, "!!!not-base64!!!").unwrap_err(),
            FriendError::InvalidCursor
        );
    }

    #[test]
    fn friends_of_friends_excludes_caller_and_own_friends() {
        let s = store();
        // a—b, a—c are friends; b—d, c—d, b—e are friends too (all accepted).
        // a's friends are b, c; b's friends are a, d, e; c's friends are a, d.
        // FoF of a: d (via b), e (via b), d (via c) — the oracle does NOT
        // dedup across referrers: each edge yields its own pair.
        s.add("a", &ids(&["b"]), "{}", "alice", 100, &|_| true);
        s.add("b", &ids(&["a"]), "{}", "bee", 100, &|_| true);
        s.add("a", &ids(&["c"]), "{}", "alice", 110, &|_| true);
        s.add("c", &ids(&["a"]), "{}", "cee", 110, &|_| true);
        s.add("b", &ids(&["d"]), "{}", "bee", 120, &|_| true);
        s.add("d", &ids(&["b"]), "{}", "dee", 120, &|_| true);
        s.add("c", &ids(&["d"]), "{}", "cee", 125, &|_| true);
        s.add("d", &ids(&["c"]), "{}", "dee", 125, &|_| true);
        s.add("b", &ids(&["e"]), "{}", "bee", 130, &|_| true);
        s.add("e", &ids(&["b"]), "{}", "eve", 130, &|_| true);
        let page = s.friends_of_friends("a", 10, "").unwrap();
        // Ordered by (source, destination): (b,d), (b,e), (c,d).
        assert_eq!(page.pairs.len(), 3);
        assert_eq!(page.pairs[0].referrer, "b");
        assert_eq!(page.pairs[0].user_id, "d");
        assert_eq!(page.pairs[1].user_id, "e");
        assert_eq!(page.pairs[2].referrer, "c");
        assert!(page.cursor.is_empty());
        // Limit 2 pages through with the (source, destination) cursor.
        let page = s.friends_of_friends("a", 2, "").unwrap();
        assert_eq!(page.pairs.len(), 2);
        let page2 = s.friends_of_friends("a", 2, &page.cursor).unwrap();
        assert_eq!(page2.pairs.len(), 1);
        assert_eq!(page2.pairs[0].user_id, "d");
        // A user with no friends gets an empty page, no cursor.
        let page = s.friends_of_friends("z", 10, "").unwrap();
        assert!(page.pairs.is_empty());
        assert!(page.cursor.is_empty());
    }
}