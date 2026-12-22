//! nakama-core — the social layer for the Nakama Rust port.
//!
//! Mirrors Nakama's `core_channel.go` (chat), `core_friend.go`, `core_group.go`
//! (guilds), `core_leaderboard.go`, and `core_notification.go`. This is the
//! plumbing the PvP / party / guild workstreams build on.
//!
//! In-memory state for now; persistent backing lands with the storage/edition phases.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

pub mod friend;
pub use friend::{
    FriendEdge, FriendError, FriendListPage, FriendOfFriendPair, FriendsOfFriendsPage, FriendStore,
    PendingFriendNotification,
};
pub mod group;
// The oracle-faithful `Group` record stays at the module path
// (`group::Group`): the crate root already carries the older, simpler
// same-named type the game-RPC handlers use. The non-colliding types are
// re-exported; the state/notification constants stay at `group::`.
pub use group::{
    GroupError, GroupListPage, GroupStore, GroupUserListPage, GroupUserView,
    PendingGroupNotification, UserGroupListPage, UserGroupView,
};
pub mod leaderboard;
// `LeaderboardRecord` stays at the module path (`leaderboard::LeaderboardRecord`):
// the crate root already carries the older, simpler same-named type the
// game-RPC handlers use.
pub use leaderboard::{Leaderboard, LeaderboardStore, LeaderboardView};
pub mod multi;
pub use multi::{MultiError, MultiUpdateRequest, MultiUpdateResult, multi_update};
pub mod notification;
pub use notification::{NotificationError, NotificationList, NotificationStore, StoredNotification};
pub mod purchase;
pub use purchase::{
    IapProvider, IapProviderRegistry, IapRegistryHandle, PurchaseError, PurchaseList,
    PurchaseStore, PurchaseStoreInput, StoredPurchase, ValidatedPurchase,
};
pub mod subscription;
pub use subscription::{
    NotificationType, StoredSubscription, SubscriptionError, SubscriptionList, SubscriptionStore,
    SubscriptionUpsert, ValidatedSubscription,
};
pub mod tournament;
pub use tournament::{
    Cron, Tournament, TournamentRecord, TournamentView, OP_BEST, OP_DECREMENT, OP_INCREMENT,
    OP_NO_OVERRIDE, OP_SET, SORT_ASC, SORT_DESC,
};
pub mod wallet;
pub use wallet::{
    WalletError, WalletLedgerEntry, WalletLedgerPage, WalletUpdate, WalletUpdateResult,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelMessage {
    pub sender: String,
    pub content: String,
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub members: HashSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardRecord {
    pub user_id: String,
    pub score: i64,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub id: u64,
    pub subject: String,
    pub content: String,
    pub read: bool,
}

#[derive(Default)]
struct CoreState {
    friends: HashMap<String, HashSet<String>>,
    groups: HashMap<String, Group>,
    leaderboards: HashMap<String, HashMap<String, LeaderboardRecord>>,
    notifications: HashMap<String, Vec<Notification>>,
    channels: HashMap<String, Vec<ChannelMessage>>,
    /// crew -> user -> appearance string (the crew-list "look", SetCrewMyLook).
    looks: HashMap<String, HashMap<String, String>>,
    /// crews with an active PollCrewInfo cycle (Start/StopPollCrewInfo).
    crew_polls: HashSet<String>,
    /// tournaments (port of core_tournament.go) + their per-iteration records.
    tournaments: HashMap<String, Tournament>,
    trecs: HashMap<String, Vec<TournamentRecord>>,
    /// user -> wallet (port of core_wallet.go) + the per-user ledger.
    wallets: HashMap<String, HashMap<String, i64>>,
    ledger: HashMap<String, Vec<WalletLedgerEntry>>,
    ledger_seq: u64,
    notif_counter: AtomicU64,
    clock: AtomicU64,
}

#[derive(Default)]
pub struct CoreService {
    state: Mutex<CoreState>,
}

impl CoreService {
    pub fn new() -> Self {
        Self::default()
    }

    fn now(&self) -> u64 {
        self.state.lock().unwrap().clock.fetch_add(1, Ordering::SeqCst)
    }

    // --- friends ---
    pub fn add_friend(&self, a: &str, b: &str) {
        let mut s = self.state.lock().unwrap();
        s.friends.entry(a.to_string()).or_default().insert(b.to_string());
        s.friends.entry(b.to_string()).or_default().insert(a.to_string());
    }
    pub fn remove_friend(&self, a: &str, b: &str) {
        let mut s = self.state.lock().unwrap();
        if let Some(set) = s.friends.get_mut(a) {
            set.remove(b);
        }
        if let Some(set) = s.friends.get_mut(b) {
            set.remove(a);
        }
    }
    pub fn list_friends(&self, user: &str) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .friends
            .get(user)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    // --- groups (guilds) ---
    pub fn create_group(&self, name: &str, creator: &str) -> String {
        let mut s = self.state.lock().unwrap();
        let id = format!("grp-{}", s.clock.fetch_add(1, Ordering::SeqCst));
        let mut members = HashSet::new();
        members.insert(creator.to_string());
        s.groups.insert(
            id.clone(),
            Group { id: id.clone(), name: name.to_string(), members },
        );
        id
    }
    pub fn list_groups(&self) -> Vec<Group> {
        self.state.lock().unwrap().groups.values().cloned().collect()
    }
    pub fn get_group(&self, group: &str) -> Option<Group> {
        self.state.lock().unwrap().groups.get(group).cloned()
    }
    pub fn delete_group(&self, group: &str) -> bool {
        self.state.lock().unwrap().groups.remove(group).is_some()
    }
    pub fn update_group(&self, group: &str, name: &str) -> bool {
        match self.state.lock().unwrap().groups.get_mut(group) {
            Some(g) => {
                g.name = name.to_string();
                true
            }
            None => false,
        }
    }
    pub fn kick_group_member(&self, group: &str, user: &str) -> bool {
        match self.state.lock().unwrap().groups.get_mut(group) {
            Some(g) => g.members.remove(user),
            None => false,
        }
    }
    pub fn user_groups(&self, user: &str) -> Vec<Group> {
        self.state
            .lock()
            .unwrap()
            .groups
            .values()
            .filter(|g| g.members.contains(user))
            .cloned()
            .collect()
    }
    pub fn search_groups(&self, name_contains: &str) -> Vec<Group> {
        self.state
            .lock()
            .unwrap()
            .groups
            .values()
            .filter(|g| g.name.to_lowercase().contains(&name_contains.to_lowercase()))
            .cloned()
            .collect()
    }
    pub fn search_groups_by_member(&self, user: &str) -> Vec<Group> {
        self.user_groups(user)
    }
    pub fn join_group(&self, group: &str, user: &str) -> bool {
        match self.state.lock().unwrap().groups.get_mut(group) {
            Some(g) => {
                g.members.insert(user.to_string());
                true
            }
            None => false,
        }
    }
    pub fn leave_group(&self, group: &str, user: &str) -> bool {
        match self.state.lock().unwrap().groups.get_mut(group) {
            Some(g) => g.members.remove(user),
            None => false,
        }
    }
    pub fn group_members(&self, group: &str) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .groups
            .get(group)
            .map(|g| g.members.iter().cloned().collect())
            .unwrap_or_default()
    }

    // --- crew look / poll (game crew UI surface) ---

    /// Store a member's appearance string within a crew (SetCrewMyLook).
    pub fn set_crew_look(&self, crew: &str, user: &str, look: &str) {
        self.state
            .lock()
            .unwrap()
            .looks
            .entry(crew.to_string())
            .or_default()
            .insert(user.to_string(), look.to_string());
    }

    pub fn crew_look(&self, crew: &str, user: &str) -> Option<String> {
        self.state
            .lock()
            .unwrap()
            .looks
            .get(crew)
            .and_then(|m| m.get(user))
            .cloned()
    }

    /// All member looks for a crew (the crew-list view).
    pub fn crew_looks(&self, crew: &str) -> HashMap<String, String> {
        self.state.lock().unwrap().looks.get(crew).cloned().unwrap_or_default()
    }

    /// Mark a crew's info-polling cycle active (StartPollCrewInfo).
    pub fn start_crew_poll(&self, crew: &str) {
        self.state.lock().unwrap().crew_polls.insert(crew.to_string());
    }

    pub fn stop_crew_poll(&self, crew: &str) {
        self.state.lock().unwrap().crew_polls.remove(crew);
    }

    pub fn crew_poll_active(&self, crew: &str) -> bool {
        self.state.lock().unwrap().crew_polls.contains(crew)
    }

    // --- leaderboards (best score per user) ---
    pub fn submit_score(
        &self,
        board: &str,
        user: &str,
        score: i64,
        metadata: serde_json::Value,
    ) -> LeaderboardRecord {
        let mut s = self.state.lock().unwrap();
        let table = s.leaderboards.entry(board.to_string()).or_default();
        let rec = table.entry(user.to_string()).or_insert_with(|| LeaderboardRecord {
            user_id: user.to_string(),
            score,
            metadata: metadata.clone(),
        });
        if score > rec.score {
            rec.score = score;
            rec.metadata = metadata;
        }
        rec.clone()
    }
    pub fn leaderboard_top(&self, board: &str, n: usize) -> Vec<LeaderboardRecord> {
        let s = self.state.lock().unwrap();
        let mut recs: Vec<LeaderboardRecord> = s
            .leaderboards
            .get(board)
            .map(|t| t.values().cloned().collect())
            .unwrap_or_default();
        recs.sort_by(|a, b| b.score.cmp(&a.score));
        recs.truncate(n);
        recs
    }

    // --- notifications ---
    pub fn send_notification(&self, user: &str, subject: &str, content: &str) -> u64 {
        let mut s = self.state.lock().unwrap();
        let id = s.notif_counter.fetch_add(1, Ordering::SeqCst);
        s.notifications
            .entry(user.to_string())
            .or_default()
            .push(Notification { id, subject: subject.to_string(), content: content.to_string(), read: false });
        id
    }
    /// Drop every notification for a user; returns how many were removed.
    pub fn delete_notifications(&self, user: &str) -> usize {
        let mut s = self.state.lock().unwrap();
        s.notifications.remove(user).map(|v| v.len()).unwrap_or(0)
    }

    /// The `n` records around `user`'s rank (inclusive), for the game's
    /// "leaderboard around me" view.
    pub fn leaderboard_around(&self, board: &str, user: &str, n: usize) -> Vec<LeaderboardRecord> {
        let top = self.leaderboard_top(board, usize::MAX);
        let idx = match top.iter().position(|r| r.user_id == user) {
            Some(i) => i,
            None => return Vec::new(),
        };
        let start = idx.saturating_sub(n);
        let end = (idx + n + 1).min(top.len());
        top[start..end].to_vec()
    }

    pub fn list_notifications(&self, user: &str) -> Vec<Notification> {
        self.state
            .lock()
            .unwrap()
            .notifications
            .get(user)
            .cloned()
            .unwrap_or_default()
    }

    // --- channels (chat) ---
    pub fn send_channel(&self, channel: &str, sender: &str, content: &str) {
        let ts = self.now();
        self.state
            .lock()
            .unwrap()
            .channels
            .entry(channel.to_string())
            .or_default()
            .push(ChannelMessage { sender: sender.to_string(), content: content.to_string(), ts });
    }
    pub fn channel_messages(&self, channel: &str) -> Vec<ChannelMessage> {
        self.state
            .lock()
            .unwrap()
            .channels
            .get(channel)
            .cloned()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_bidirectional() {
        let c = CoreService::new();
        c.add_friend("a", "b");
        assert_eq!(c.list_friends("a"), vec!["b".to_string()]);
        assert_eq!(c.list_friends("b"), vec!["a".to_string()]);
        c.remove_friend("a", "b");
        assert!(c.list_friends("a").is_empty());
    }

    #[test]
    fn group_join_leave() {
        let c = CoreService::new();
        let g = c.create_group("crew", "host");
        assert!(c.join_group(&g, "joiner"));
        assert_eq!(c.group_members(&g).len(), 2);
        assert!(c.leave_group(&g, "joiner"));
        assert_eq!(c.group_members(&g).len(), 1);
    }

    #[test]
    fn leaderboard_keeps_best_and_sorts() {
        let c = CoreService::new();
        c.submit_score("lb", "a", 10, serde_json::json!({}));
        c.submit_score("lb", "a", 5, serde_json::json!({}));
        c.submit_score("lb", "b", 20, serde_json::json!({}));
        let top = c.leaderboard_top("lb", 5);
        assert_eq!(top[0].user_id, "b");
        assert_eq!(top[0].score, 20);
        assert_eq!(top[1].score, 10); // best of a kept
    }

    #[test]
    fn crew_look_and_poll_flags() {
        let c = CoreService::new();
        let g = c.create_group("crew", "a");
        c.set_crew_look(&g, "a", "captain-hat");
        assert_eq!(c.crew_look(&g, "a").as_deref(), Some("captain-hat"));
        assert_eq!(c.crew_looks(&g).len(), 1);
        assert!(!c.crew_poll_active(&g));
        c.start_crew_poll(&g);
        assert!(c.crew_poll_active(&g));
        c.stop_crew_poll(&g);
        assert!(!c.crew_poll_active(&g));
    }

    #[test]
    fn channel_and_notification() {
        let c = CoreService::new();
        c.send_channel("crew-1", "host", "assemble");
        assert_eq!(c.channel_messages("crew-1").len(), 1);
        let id = c.send_notification("host", "raid", "go");
        let id2 = c.send_notification("host", "raid", "go");
        assert!(id2 > id); // ids increase
        assert_eq!(c.list_notifications("host").len(), 2);
    }
}