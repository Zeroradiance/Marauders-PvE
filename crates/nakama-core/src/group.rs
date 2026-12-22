//! The group store — the port of the oracle's `core_group.go` persistence
//! layer that the native `api_group.go` surface sits on. The older, simpler
//! `CoreService` groups (the ones the game-RPC handlers use) stay as they are;
//! this is the oracle-faithful store the native surface talks to, in the same
//! mold as the purchase / subscription / tournament / leaderboard /
//! notification / friend stores.
//!
//! The oracle models a group as a `groups` row plus a `group_edge` table of
//! directed edges `(source_id, destination_id)` carrying a state and a
//! `position`. `groupAddUser` inserts BOTH directions with the same state +
//! position, so membership is normally symmetric; the one asymmetric case is a
//! ban (the `(group→user)` edge goes to state 4 while the reverse edge is
//! deleted). Group-user states:
//! - `0` superadmin (full control; the creator),
//! - `1` admin,
//! - `2` member,
//! - `3` join request (the oracle's `JOIN_REQUEST`),
//! - `4` ban (the oracle's `BANNED_CODE`, not in the proto enum).
//!
//! Ported faithfully (see each method for the exact oracle query it mirrors):
//! - `create`: the unique-name guard (`ErrGroupNameInUse`), `edge_count`
//!   seeded at 1 for the creator, and the creator's superadmin edge pair;
//! - `update`: the superadmin/admin permission check, the no-op / not-updated
//!   / name-in-use error ladder, and the per-field SET construction;
//! - `delete`: the superadmin-only permission check and the group + all-edge
//!   removal (a missing group is a silent success);
//! - `join`: the full-group guard, the closed-group join-request branch (state
//!   3 + admin notifications, no count bump) vs the open-group member branch
//!   (state 2 + count bump under the max guard), both treating an existing
//!   edge as a silent success;
//! - `leave`: the banned no-op, the last-superadmin ladder (convert to delete
//!   when the caller is the only member), the both-directions removal, and the
//!   count decrement only for states < 3;
//! - `add_users`: the caller permission ladder, the per-user join-request
//!   acceptance (state 3 → 2) vs fresh member insert, the repeated-operation
//!   no-message path, and the GroupAdd notifications;
//! - `ban_users` / `kick_users`: the caller permission ladder, the
//!   superadmin-vs-admin delete guards (including the "not the last
//!   superadmin" guard), the ban's state-4 upsert, and the count decrement
//!   only for deleted states < 3;
//! - `promote_users` / `demote_users`: the caller permission ladder, the
//!   MEMBER-bounded state shift (promote `(myState, 2]` down, demote
//!   `[myState, 2)` up), the superadmin demote guard, and the promote's
//!   count-bump-on-new-state-2 check (mirrored verbatim);
//! - `list_group_users` / `list_user_groups`: the `(state, position)` ordering,
//!   the limit+1 overflow cursor `{state, position}`, the cursor/filter
//!   mismatch invalidation, and the default `state 0..3` window (banned users
//!   hidden unless explicitly filtered);
//! - `list_groups`: the oracle's nine filter branches (name-only ILIKE, and
//!   the open/lang/edge-count combinations) with their per-branch ordering and
//!   cursor comparisons, reproduced branch for branch.
//!
//! Documented divergences from the oracle:
//! - group ids are zero-padded monotonic seq strings (`g000000000007`), not
//!   uuids (house ids are not uuids); the padding keeps id ordering identical
//!   to creation order, which the listing cursors' id tiebreaks rely on;
//! - edge `position` is a monotonic per-store sequence rather than wall-clock
//!   nanos; it is strictly increasing, so the `(state, position)` ordering the
//!   oracle's queries and cursors rely on holds exactly;
//! - the oracle's `disable_time` column (a console-only soft-disable sentinel,
//!   `'1970-01-01 00:00:00 UTC'` = active) is not modelled — the house has no
//!   group-disable operation, so every stored group is active and the oracle's
//!   `disable_time` guards reduce to plain group-existence checks;
//! - cursors are base64url(JSON) rather than gob-encoded;
//! - `add`/`ban`/`kick`/`promote`/`demote` take an `exists` / username-lookup
//!   closure because the oracle checks user existence inside its SQL
//!   (`SELECT username FROM users WHERE id = ...`); the house keeps user
//!   records in the auth service, so the surface passes a lookup in;
//! - the oracle's realtime fan-out (group-channel messages, presence removal)
//!   stays with the message router / channel surface; the returned
//!   `PendingGroupNotification` list is the persistence half the surface hands
//!   to the notification store;
//! - user lookups that fail on listings (the oracle's inner join dropping
//!   edges whose destination account is gone) are the surface's job: skip
//!   those rows, as the oracle does.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::wallet::{b64url_decode, b64url_encode};

/// Group open/closed state (the oracle's `groups.state`).
pub const GROUP_STATE_OPEN: i32 = 0;
pub const GROUP_STATE_CLOSED: i32 = 1;

/// Group-user (group_edge) states.
pub const GROUP_SUPERADMIN: i32 = 0;
pub const GROUP_ADMIN: i32 = 1;
pub const GROUP_MEMBER: i32 = 2;
pub const GROUP_JOIN_REQUEST: i32 = 3;
/// The oracle's `BANNED_CODE` — not part of the proto's state enum.
pub const GROUP_BANNED: i32 = 4;

/// The group notification codes (the oracle's `core_notification.go` consts).
pub const NOTIF_GROUP_ADD: i32 = -4;
pub const NOTIF_GROUP_JOIN_REQUEST: i32 = -5;

/// A group record as the surface sees it (the oracle's `api.Group` minus the
/// proto wrapper types).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub creator_id: String,
    pub name: String,
    pub description: String,
    pub avatar_url: String,
    pub lang_tag: String,
    /// The group's JSON metadata document (`{}` when unset).
    pub metadata: String,
    pub open: bool,
    pub edge_count: i32,
    pub max_count: i32,
    pub create_time: i64,
    pub update_time: i64,
}

/// One group-member row before the user-object join (`list_group_users`).
#[derive(Debug, Clone)]
pub struct GroupUserView {
    pub user_id: String,
    pub state: i32,
}

/// A `list_group_users` page before the user-object join.
#[derive(Debug, Clone)]
pub struct GroupUserListPage {
    pub users: Vec<GroupUserView>,
    /// Empty when the page did not overflow.
    pub cursor: String,
}

/// One user-group row before the group-object join is complete
/// (`list_user_groups`).
#[derive(Debug, Clone)]
pub struct UserGroupView {
    pub group: Group,
    pub state: i32,
}

/// A `list_user_groups` page.
#[derive(Debug, Clone)]
pub struct UserGroupListPage {
    pub groups: Vec<UserGroupView>,
    /// Empty when the page did not overflow.
    pub cursor: String,
}

/// A `list_groups` page.
#[derive(Debug, Clone)]
pub struct GroupListPage {
    pub groups: Vec<Group>,
    /// Empty when the page did not overflow.
    pub cursor: String,
}

/// A notification the surface should persist through the notification store
/// after a successful membership operation (the oracle's notification fan-out,
/// persistence half).
#[derive(Debug, Clone)]
pub struct PendingGroupNotification {
    /// The recipient of the notification.
    pub to: String,
    pub code: i32,
    pub subject: String,
    /// The notification's JSON content document.
    pub content: String,
}

/// The oracle's group error sentinels (`runtime.ErrGroup*` + the listing
/// cursor errors). The HTTP surface maps each to its gateway status + text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
    /// `runtime.ErrGroupNameInUse`
    GroupNameInUse,
    /// `runtime.ErrGroupPermissionDenied`
    PermissionDenied,
    /// `runtime.ErrGroupNoUpdateOps`
    NoUpdateOps,
    /// `runtime.ErrGroupNotUpdated`
    NotUpdated,
    /// `runtime.ErrGroupNotFound`
    NotFound,
    /// `runtime.ErrGroupFull`
    Full,
    /// `runtime.ErrGroupUserNotFound`
    UserNotFound,
    /// `runtime.ErrGroupLastSuperadmin`
    LastSuperadmin,
    /// `runtime.ErrGroupUserInvalidCursor` / `runtime.ErrUserGroupInvalidCursor`
    InvalidCursor,
    /// `runtime.ErrGroupCreatorInvalid` (the house's users always exist, so
    /// this is structurally unreachable, but mirrored for completeness).
    CreatorInvalid,
    /// The oracle's `StatusError(InvalidArgument, "name filter cannot be
    /// combined with any other filter")` from `ListGroups`.
    InvalidFilterCombination,
}

impl fmt::Display for GroupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GroupError::GroupNameInUse => write!(f, "group name is in use"),
            GroupError::PermissionDenied => write!(f, "group permission denied"),
            GroupError::NoUpdateOps => write!(f, "no group update operations"),
            GroupError::NotUpdated => write!(f, "group not updated"),
            GroupError::NotFound => write!(f, "group not found"),
            GroupError::Full => write!(f, "group is full"),
            GroupError::UserNotFound => write!(f, "group user not found"),
            GroupError::LastSuperadmin => write!(f, "last superadmin cannot leave"),
            GroupError::InvalidCursor => write!(f, "cursor is invalid"),
            GroupError::CreatorInvalid => write!(f, "group creator invalid"),
            GroupError::InvalidFilterCombination => {
                write!(f, "name filter cannot be combined with any other filter")
            }
        }
    }
}

/// One `group_edge` row (the oracle's table row).
#[derive(Debug, Clone)]
struct GroupEdge {
    position: i64,
    state: i32,
    /// The group id (edges are inserted with the group on one side).
    source: String,
    destination: String,
}

#[derive(Default)]
struct GroupState {
    /// id → record.
    groups: HashMap<String, Group>,
    /// `(source_id, destination_id)` → edge. Both directions are stored
    /// separately, exactly as the oracle's table does.
    edges: HashMap<(String, String), GroupEdge>,
    /// name → id (the oracle's unique name constraint).
    names: HashMap<String, String>,
    /// Monotonic edge-position source (divergence: not wall-clock nanos).
    seq: i64,
    /// Monotonic group-id source.
    group_seq: i64,
}

impl GroupState {
    fn edge(&self, source: &str, destination: &str) -> Option<&GroupEdge> {
        self.edges.get(&(source.to_string(), destination.to_string()))
    }
}

#[derive(Default)]
pub struct GroupStore {
    state: Mutex<GroupState>,
}

impl GroupStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The oracle's `groupCheckUserPermission` lookup: the user's state on the
    /// group→user edge, if any. The channel surface gates group channels with
    /// `state <= GROUP_MEMBER` (member or above passes; requested/banned do
    /// not), and a missing edge is "not allowed".
    pub fn user_state(&self, group_id: &str, user_id: &str) -> Option<i32> {
        self.state.lock().unwrap().edge(group_id, user_id).map(|e| e.state)
    }

    /// The core `CreateGroup`: the unique-name guard, the `edge_count` seed of
    /// 1 for the creator, and the creator's superadmin edge pair. Returns the
    /// new group.
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &self,
        user: &str,
        creator: &str,
        name: &str,
        lang: &str,
        description: &str,
        avatar_url: &str,
        metadata: &str,
        open: bool,
        max_count: i32,
        now: i64,
    ) -> Result<Group, GroupError> {
        let mut s = self.state.lock().unwrap();
        if s.names.contains_key(name) {
            return Err(GroupError::GroupNameInUse);
        }
        s.group_seq += 1;
        let id = format!("g{:012}", s.group_seq);
        let group = Group {
            id: id.clone(),
            creator_id: creator.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            avatar_url: avatar_url.to_string(),
            lang_tag: lang.to_string(),
            metadata: if metadata.is_empty() { "{}".to_string() } else { metadata.to_string() },
            open,
            // The oracle seeds edge_count at 1 for the creator; the
            // creator's edge pair is added below without a further bump.
            edge_count: 1,
            max_count,
            create_time: now,
            update_time: now,
        };
        s.names.insert(name.to_string(), id.clone());
        s.groups.insert(id.clone(), group.clone());
        // The creator becomes superadmin: groupAddUser(user, state 0).
        s.seq += 1;
        let position = s.seq;
        s.edges.insert(
            (id.clone(), user.to_string()),
            GroupEdge { position, state: GROUP_SUPERADMIN, source: id.clone(), destination: user.to_string() },
        );
        s.edges.insert(
            (user.to_string(), id.clone()),
            GroupEdge { position, state: GROUP_SUPERADMIN, source: user.to_string(), destination: id.clone() },
        );
        Ok(group)
    }

    /// The fields an `update` can change (the oracle's nullable wrappers).
    /// `None` = leave the column alone.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        group_id: &str,
        user: &str,
        name: Option<&str>,
        lang: Option<&str>,
        description: Option<&str>,
        avatar_url: Option<&str>,
        metadata: Option<&str>,
        open: Option<bool>,
        max_count: Option<i32>,
        now: i64,
    ) -> Result<(), GroupError> {
        let mut s = self.state.lock().unwrap();
        // Permission first (the oracle checks it before building the SET
        // clause): superadmin or admin (state <= 1); no edge → denied.
        match s.edge(group_id, user) {
            None => return Err(GroupError::PermissionDenied),
            Some(e) if e.state > GROUP_ADMIN => return Err(GroupError::PermissionDenied),
            Some(_) => {}
        }
        // No fields given at all → NoUpdateOps (the oracle's empty statement
        // list). Fields given but identical still count as an update (Postgres
        // reports an affected row), so there is no "unchanged" error here.
        let fields_given = name.is_some()
            || lang.is_some()
            || description.is_some()
            || avatar_url.is_some()
            || metadata.is_some()
            || open.is_some()
            || max_count.is_some();
        if !fields_given {
            return Err(GroupError::NoUpdateOps);
        }
        if !s.groups.contains_key(group_id) {
            return Err(GroupError::NotUpdated);
        }
        // The unique-name guard runs before any mutation, mirroring the
        // oracle's single-UPDATE atomicity (a name clash rolls the whole
        // update back).
        if let Some(n) = name {
            if let Some(other) = s.names.get(n) {
                if other != group_id {
                    return Err(GroupError::GroupNameInUse);
                }
            }
        }
        let old_name = s.groups.get(group_id).map(|g| g.name.clone()).unwrap_or_default();
        if let Some(group) = s.groups.get_mut(group_id) {
            if let Some(l) = lang {
                group.lang_tag = l.to_string();
            }
            if let Some(d) = description {
                group.description = d.to_string();
            }
            if let Some(a) = avatar_url {
                group.avatar_url = a.to_string();
            }
            if let Some(m) = metadata {
                group.metadata = m.to_string();
            }
            if let Some(o) = open {
                group.open = o;
            }
            if let Some(mc) = max_count {
                group.max_count = mc;
            }
            if let Some(n) = name {
                group.name = n.to_string();
            }
            group.update_time = now;
        }
        // Reindex the name last (the group borrow has ended by now).
        if let Some(n) = name {
            if n != old_name {
                s.names.remove(&old_name);
                s.names.insert(n.to_string(), group_id.to_string());
            }
        }
        Ok(())
    }

    /// The core `DeleteGroup`: permission first (superadmin-only — a caller
    /// with no edge, including one deleting a missing group, is denied by the
    /// oracle's `groupCheckUserPermission`), then the group + all its edges
    /// removed. The missing-group silent-success branch only applies to the
    /// anomalous caller-has-edge-but-no-group-row case.
    pub fn delete(&self, group_id: &str, user: &str) -> Result<(), GroupError> {
        let mut s = self.state.lock().unwrap();
        // Permission: superadmin only (state <= 0); no edge → denied.
        match s.edge(group_id, user) {
            None => return Err(GroupError::PermissionDenied),
            Some(e) if e.state > GROUP_SUPERADMIN => return Err(GroupError::PermissionDenied),
            Some(_) => {}
        }
        if s.groups.remove(group_id).is_none() {
            // The oracle deletes nothing and succeeds when the group is absent.
            return Ok(());
        }
        s.names.retain(|_, id| id != group_id);
        s.edges.retain(|(src, dst), _| src != group_id && dst != group_id);
        Ok(())
    }

    /// The core `JoinGroup`: the full-group guard, then the closed-group
    /// join-request branch (state 3 + admin notifications, no count bump) vs
    /// the open-group member branch (state 2 + count bump under the max
    /// guard). An existing edge is a silent success in both branches.
    pub fn join(
        &self,
        group_id: &str,
        user: &str,
        username: &str,
        now: i64,
    ) -> Result<Vec<PendingGroupNotification>, GroupError> {
        let mut s = self.state.lock().unwrap();
        let group = match s.groups.get(group_id) {
            Some(g) => g.clone(),
            None => return Err(GroupError::NotFound),
        };
        if group.edge_count >= group.max_count {
            return Err(GroupError::Full);
        }
        let mut out = Vec::new();
        if !group.open {
            // Closed group: a join request. An existing edge (either direction)
            // is a silent success (the oracle's unique-violation → nil).
            if s.edge(group_id, user).is_some() || s.edge(user, group_id).is_some() {
                return Ok(out);
            }
            s.seq += 1;
            let position = s.seq;
            s.edges.insert(
                (group_id.to_string(), user.to_string()),
                GroupEdge { position, state: GROUP_JOIN_REQUEST, source: group_id.to_string(), destination: user.to_string() },
            );
            s.edges.insert(
                (user.to_string(), group_id.to_string()),
                GroupEdge { position, state: GROUP_JOIN_REQUEST, source: user.to_string(), destination: group_id.to_string() },
            );
            // Notify the superadmins/admins of the request.
            let admins: Vec<String> = s
                .edges
                .values()
                .filter(|e| e.source == group_id && (e.state == GROUP_SUPERADMIN || e.state == GROUP_ADMIN))
                .map(|e| e.destination.clone())
                .collect();
            let content = serde_json::json!({"group_id": group_id, "username": username}).to_string();
            for admin in admins {
                out.push(PendingGroupNotification {
                    to: admin,
                    code: NOTIF_GROUP_JOIN_REQUEST,
                    subject: format!("User {username} wants to join your group"),
                    content: content.clone(),
                });
            }
            return Ok(out);
        }
        // Open group: become a member, bumping the count under the max guard.
        if s.edge(group_id, user).is_some() || s.edge(user, group_id).is_some() {
            return Ok(out);
        }
        if group.edge_count + 1 > group.max_count {
            return Err(GroupError::Full);
        }
        s.seq += 1;
        let position = s.seq;
        s.edges.insert(
            (group_id.to_string(), user.to_string()),
            GroupEdge { position, state: GROUP_MEMBER, source: group_id.to_string(), destination: user.to_string() },
        );
        s.edges.insert(
            (user.to_string(), group_id.to_string()),
            GroupEdge { position, state: GROUP_MEMBER, source: user.to_string(), destination: group_id.to_string() },
        );
        if let Some(g) = s.groups.get_mut(group_id) {
            g.edge_count += 1;
            g.update_time = now;
        }
        Ok(out)
    }

    /// The core `LeaveGroup`: the banned no-op, the last-superadmin ladder,
    /// the both-directions removal, and the count decrement only for states
    /// < 3. Returns the deleted state so the surface can mirror the oracle's
    /// channel-message decision (the channel fan-out itself stays external).
    pub fn leave(&self, group_id: &str, user: &str, now: i64) -> Result<(), GroupError> {
        let mut s = self.state.lock().unwrap();
        let my_state = match s.edge(group_id, user) {
            None => return Ok(()), // no relationship: success
            Some(e) => e.state,
        };
        if my_state == GROUP_BANNED {
            return Ok(()); // banned: a silent no-op
        }
        if my_state == GROUP_SUPERADMIN {
            // Count the other superadmins and members (states 0/1/2).
            let mut other_superadmins = 0i32;
            let mut other_members = 0i32;
            for e in s.edges.values() {
                if e.source == group_id && e.destination != user {
                    match e.state {
                        GROUP_SUPERADMIN => {
                            other_superadmins += 1;
                            other_members += 1;
                        }
                        GROUP_ADMIN | GROUP_MEMBER => other_members += 1,
                        _ => {}
                    }
                }
            }
            if other_superadmins == 0 {
                if other_members == 0 {
                    // The caller is the last member: convert to a deletion.
                    return self.delete_inner(&mut s, group_id);
                }
                return Err(GroupError::LastSuperadmin);
            }
        }
        // Remove both edge directions; decrement the count for states < 3.
        s.edges.remove(&(group_id.to_string(), user.to_string()));
        s.edges.remove(&(user.to_string(), group_id.to_string()));
        if my_state < GROUP_JOIN_REQUEST {
            if let Some(g) = s.groups.get_mut(group_id) {
                g.edge_count = (g.edge_count - 1).max(0);
                g.update_time = now;
            }
        }
        Ok(())
    }

    /// The `deleteGroup` transaction body, factored out so `leave`'s
    /// last-member path can reuse it under the same lock.
    fn delete_inner(&self, s: &mut GroupState, group_id: &str) -> Result<(), GroupError> {
        if s.groups.remove(group_id).is_none() {
            return Ok(());
        }
        s.names.retain(|_, id| id != group_id);
        s.edges.retain(|(src, dst), _| src != group_id && dst != group_id);
        Ok(())
    }

    /// The core `AddGroupUsers`: the caller permission ladder, then per user
    /// the join-request acceptance (state 3 → 2) vs a fresh member insert,
    /// with the repeated-operation no-message path and the GroupAdd
    /// notifications. `exists`/`username_of` stand in for the oracle's
    /// `SELECT username FROM users` lookup.
    pub fn add_users(
        &self,
        group_id: &str,
        caller: &str,
        user_ids: &[String],
        now: i64,
        username_of: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Vec<PendingGroupNotification>, GroupError> {
        let mut s = self.state.lock().unwrap();
        // Caller permission: a member of state <= 1; no edge → denied.
        match s.edge(group_id, caller) {
            None => return Err(GroupError::PermissionDenied),
            Some(e) if e.state > GROUP_ADMIN => return Err(GroupError::PermissionDenied),
            Some(_) => {}
        }
        let group = match s.groups.get(group_id) {
            Some(g) => g.clone(),
            None => return Err(GroupError::NotFound),
        };
        let mut out = Vec::new();
        for uid in user_ids {
            if uid == caller {
                continue;
            }
            // The user must exist (the oracle's username lookup).
            if username_of(uid).is_none() {
                return Err(GroupError::UserNotFound);
            }
            let mut increment = true;
            if s.edge(group_id, uid).is_none() && s.edge(uid, group_id).is_none() {
                // A fresh member.
                if group.edge_count + 1 > group.max_count {
                    return Err(GroupError::Full);
                }
                s.seq += 1;
                let position = s.seq;
                s.edges.insert(
                    (group_id.to_string(), uid.clone()),
                    GroupEdge { position, state: GROUP_MEMBER, source: group_id.to_string(), destination: uid.clone() },
                );
                s.edges.insert(
                    (uid.clone(), group_id.to_string()),
                    GroupEdge { position, state: GROUP_MEMBER, source: uid.clone(), destination: group_id.to_string() },
                );
                if let Some(g) = s.groups.get_mut(group_id) {
                    g.edge_count += 1;
                    g.update_time = now;
                }
            } else {
                // An existing edge: accept it only if it was a join request
                // (state 3 → 2 in both directions); anything else is a
                // repeated/failed operation with no message.
                let updated =
                    self.update_user_state(&mut s, group_id, uid, GROUP_JOIN_REQUEST, GROUP_MEMBER, now);
                if updated != 2 {
                    increment = false;
                }
                if increment && group.edge_count + 1 > group.max_count {
                    return Err(GroupError::Full);
                }
                if increment {
                    if let Some(g) = s.groups.get_mut(group_id) {
                        g.edge_count += 1;
                        g.update_time = now;
                    }
                }
            }
            if !increment {
                continue;
            }
            let content =
                serde_json::json!({"group_id": group_id, "name": group.name}).to_string();
            out.push(PendingGroupNotification {
                to: uid.clone(),
                code: NOTIF_GROUP_ADD,
                subject: format!("You've been added to group {}", group.name),
                content,
            });
        }
        Ok(out)
    }

    /// The oracle's `groupUpdateUserState`: move both edge directions from
    /// `from_state` to `to_state`, returning the number of rows touched.
    fn update_user_state(
        &self,
        s: &mut GroupState,
        group_id: &str,
        user_id: &str,
        from_state: i32,
        to_state: i32,
        now: i64,
    ) -> i32 {
        let _ = now;
        let mut updated = 0;
        for key in [
            (group_id.to_string(), user_id.to_string()),
            (user_id.to_string(), group_id.to_string()),
        ] {
            if let Some(e) = s.edges.get_mut(&key) {
                if e.state == from_state {
                    e.state = to_state;
                    updated += 1;
                }
            }
        }
        updated
    }

    /// The core `BanGroupUsers` / `KickGroupUsers` shared body: the caller
    /// permission ladder, then per user the superadmin-vs-admin delete guard
    /// and the count decrement for deleted states < 3. `ban` additionally
    /// upserts the state-4 edge. Returns the usernames of the kicked/banned
    /// users (the oracle looks them up for the channel message; the house
    /// surfaces them for the caller's logging).
    pub fn remove_users(
        &self,
        group_id: &str,
        caller: &str,
        user_ids: &[String],
        ban: bool,
        now: i64,
        username_of: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Vec<String>, GroupError> {
        let mut s = self.state.lock().unwrap();
        let my_state = match s.edge(group_id, caller) {
            None => return Err(GroupError::PermissionDenied),
            Some(e) => {
                if e.state > GROUP_ADMIN {
                    return Err(GroupError::PermissionDenied);
                }
                e.state
            }
        };
        // Only KICK has the oracle's explicit group-existence pre-check
        // (ErrGroupNotFound). BAN has none — its per-user DELETE carries an
        // inline EXISTS guard, so a missing group deletes zero rows and the
        // whole ban is a silent no-op success.
        if !ban && !s.groups.contains_key(group_id) {
            return Err(GroupError::NotFound);
        }
        let mut kicked = Vec::new();
        for uid in user_ids {
            if uid == caller {
                continue;
            }
            // Delete the edge pair under the caller-state guard, capturing the
            // deleted state (the oracle's RETURNING state).
            let deleted_state = self.delete_edge_pair_guarded(&mut s, group_id, uid, my_state);
            let Some(deleted_state) = deleted_state else {
                continue; // no matching edge: skip this user
            };
            if ban {
                // Upsert the state-4 ban edge (group → user).
                s.seq += 1;
                let position = s.seq;
                s.edges.insert(
                    (group_id.to_string(), uid.clone()),
                    GroupEdge { position, state: GROUP_BANNED, source: group_id.to_string(), destination: uid.clone() },
                );
            }
            if deleted_state < GROUP_JOIN_REQUEST {
                if let Some(g) = s.groups.get_mut(group_id) {
                    g.edge_count = (g.edge_count - 1).max(0);
                    g.update_time = now;
                }
                match username_of(uid) {
                    Some(name) => kicked.push(name),
                    None => return Err(GroupError::UserNotFound),
                }
            }
        }
        Ok(kicked)
    }

    /// The oracle's ban/kick DELETE: superadmin callers delete any state but
    /// are guarded against removing the last superadmin; admin callers delete
    /// only states > 1. Returns the deleted state, or `None` when no edge
    /// matched.
    fn delete_edge_pair_guarded(
        &self,
        s: &mut GroupState,
        group_id: &str,
        uid: &str,
        my_state: i32,
    ) -> Option<i32> {
        // The oracle's inline `AND EXISTS (SELECT id FROM groups ...)` guard
        // on the DELETE: a missing group matches zero rows for every user.
        if !s.groups.contains_key(group_id) {
            return None;
        }
        let fwd_key = (group_id.to_string(), uid.to_string());
        let rev_key = (uid.to_string(), group_id.to_string());
        let fwd = s.edges.get(&fwd_key);
        let rev = s.edges.get(&rev_key);
        // The oracle's per-direction delete predicate.
        let fwd_ok = match fwd {
            None => false,
            Some(e) if my_state == GROUP_SUPERADMIN => {
                // Superadmin: delete any state, unless this is the last
                // superadmin (the NOT(...) guard).
                let is_superadmin = e.state == GROUP_SUPERADMIN;
                let is_last = is_superadmin && {
                    s.edges.values().filter(|o| o.source == group_id && o.destination != uid && o.state == GROUP_SUPERADMIN).count() == 0
                };
                !is_last
            }
            Some(e) => e.state > GROUP_ADMIN, // admin: states > 1 only
        };
        let rev_ok = match rev {
            None => false,
            Some(e) if my_state == GROUP_SUPERADMIN => {
                let is_superadmin = e.state == GROUP_SUPERADMIN;
                let is_last = is_superadmin && {
                    s.edges.values().filter(|o| o.source == group_id && o.destination != uid && o.state == GROUP_SUPERADMIN).count() == 0
                };
                !is_last
            }
            Some(e) => e.state > GROUP_ADMIN,
        };
        if !fwd_ok && !rev_ok {
            return None;
        }
        // The deleted state: both directions carry the same state, so either
        // matches the oracle's RETURNING state.
        let deleted_state = fwd.map(|e| e.state).or_else(|| rev.map(|e| e.state)).unwrap_or(0);
        if fwd_ok {
            s.edges.remove(&fwd_key);
        }
        if rev_ok {
            s.edges.remove(&rev_key);
        }
        Some(deleted_state)
    }

    /// The core `PromoteGroupUsers` / `DemoteGroupUsers` shared body: the
    /// caller permission ladder, the group-existence check, then per user the
    /// MEMBER-bounded state shift. `promote` shifts `(myState, 2]` down by 1
    /// (bumping the count when the new state is 2, mirroring the oracle's
    /// check); `demote` shifts `[myState, 2)` up by 1 (superadmin demotions
    /// guarded on another superadmin existing).
    pub fn shift_users(
        &self,
        group_id: &str,
        caller: &str,
        user_ids: &[String],
        promote: bool,
        now: i64,
        username_of: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(), GroupError> {
        let mut s = self.state.lock().unwrap();
        let my_state = match s.edge(group_id, caller) {
            None => return Err(GroupError::PermissionDenied),
            Some(e) => {
                if e.state > GROUP_ADMIN {
                    return Err(GroupError::PermissionDenied);
                }
                e.state
            }
        };
        if !s.groups.contains_key(group_id) {
            return Err(GroupError::NotFound);
        }
        for uid in user_ids {
            if uid == caller {
                continue;
            }
            let fwd_key = (group_id.to_string(), uid.to_string());
            let rev_key = (uid.to_string(), group_id.to_string());
            if promote {
                // state ∈ (myState, 2] → state - 1.
                let matches = |e: &GroupEdge| e.state > 0 && e.state > my_state && e.state <= GROUP_MEMBER;
                let mut new_state = None;
                for key in [&fwd_key, &rev_key] {
                    if let Some(e) = s.edges.get_mut(key) {
                        if matches(e) {
                            e.state -= 1;
                            new_state = Some(e.state);
                        }
                    }
                }
                let Some(new_state) = new_state else { continue };
                // The oracle's count bump on a new state of 2 (mirrored
                // verbatim; unreachable given the state bound, but faithful).
                if new_state == GROUP_MEMBER {
                    let g = s.groups.get(group_id).unwrap();
                    if g.edge_count + 1 > g.max_count {
                        return Err(GroupError::Full);
                    }
                    if let Some(g) = s.groups.get_mut(group_id) {
                        g.edge_count += 1;
                        g.update_time = now;
                    }
                }
            } else {
                // Demote: state ∈ [myState, 2) → state + 1. Superadmin
                // demotions need another superadmin to exist.
                if my_state == GROUP_SUPERADMIN {
                    let others = s
                        .edges
                        .values()
                        .filter(|o| {
                            o.source == group_id && o.destination != *uid && o.state == GROUP_SUPERADMIN
                        })
                        .count();
                    if others == 0 {
                        continue; // the last superadmin cannot be demoted
                    }
                }
                let matches = |e: &GroupEdge| e.state >= my_state && e.state < GROUP_MEMBER;
                let mut matched = false;
                for key in [&fwd_key, &rev_key] {
                    if let Some(e) = s.edges.get_mut(key) {
                        if matches(e) {
                            e.state += 1;
                            matched = true;
                        }
                    }
                }
                if !matched {
                    continue;
                }
            }
            // The oracle looks up the username for the channel message.
            if username_of(uid).is_none() {
                return Err(GroupError::UserNotFound);
            }
        }
        Ok(())
    }

    /// The core `ListGroupUsers`: the group's edges ordered by `(state,
    /// position)`, the limit+1 overflow cursor `{state, position}`, and the
    /// default `0..3` state window (banned users hidden unless a state filter
    /// is given). The oracle inner-joins `users`, so edges whose destination
    /// account is gone are dropped *before* the limit/cursor are computed —
    /// the `exists` closure mirrors that join. `limit == 0` selects every row
    /// with no cursor (the console API path); the client surface always passes
    /// a non-zero limit.
    pub fn list_group_users(
        &self,
        group_id: &str,
        limit: usize,
        state: Option<i32>,
        cursor: &str,
        exists: &dyn Fn(&str) -> bool,
    ) -> Result<GroupUserListPage, GroupError> {
        let s = self.state.lock().unwrap();
        let incoming = decode_edge_cursor(cursor, state)?;
        let mut rows: Vec<&GroupEdge> = s
            .edges
            .values()
            .filter(|e| e.source == group_id)
            .filter(|e| match state {
                Some(st) => e.state == st,
                None => e.state >= 0 && e.state <= 3,
            })
            .filter(|e| exists(&e.destination))
            .filter(|e| match &incoming {
                None => true,
                Some(c) => (e.state as i64, e.position) >= (c.state, c.position),
            })
            .collect();
        rows.sort_by_key(|e| (e.state, e.position));
        let mut users = Vec::new();
        let mut out_cursor = String::new();
        for e in rows.iter() {
            if limit != 0 && users.len() == limit {
                out_cursor = encode_edge_cursor(&EdgeListCursor {
                    state: e.state as i64,
                    position: e.position,
                });
                break;
            }
            users.push(GroupUserView { user_id: e.destination.clone(), state: e.state });
        }
        Ok(GroupUserListPage { users, cursor: out_cursor })
    }

    /// The core `ListUserGroups`: the user's group edges (`source == user`)
    /// ordered by `(state, position)`, joined against the `groups` table (the
    /// oracle's inner join — edges whose group is gone are dropped; the house
    /// keeps that referential integrity, so the join never actually drops a
    /// row). Same cursor shape and default `0..3` window as
    /// `list_group_users`.
    pub fn list_user_groups(
        &self,
        user_id: &str,
        limit: usize,
        state: Option<i32>,
        cursor: &str,
    ) -> Result<UserGroupListPage, GroupError> {
        let s = self.state.lock().unwrap();
        let incoming = decode_edge_cursor(cursor, state)?;
        let mut rows: Vec<&GroupEdge> = s
            .edges
            .values()
            .filter(|e| e.source == user_id)
            .filter(|e| match state {
                Some(st) => e.state == st,
                None => e.state >= 0 && e.state <= 3,
            })
            .filter(|e| s.groups.contains_key(&e.destination))
            .filter(|e| match &incoming {
                None => true,
                Some(c) => (e.state as i64, e.position) >= (c.state, c.position),
            })
            .collect();
        rows.sort_by_key(|e| (e.state, e.position));
        let mut groups = Vec::new();
        let mut out_cursor = String::new();
        for e in rows.iter() {
            if limit != 0 && groups.len() == limit {
                out_cursor = encode_edge_cursor(&EdgeListCursor {
                    state: e.state as i64,
                    position: e.position,
                });
                break;
            }
            if let Some(g) = s.groups.get(&e.destination) {
                groups.push(UserGroupView { group: g.clone(), state: e.state });
            }
        }
        Ok(UserGroupListPage { groups, cursor: out_cursor })
    }

    /// The core `ListGroups`: the oracle's nine filter branches, each with its
    /// own predicate, `ORDER BY`, and cursor comparison, reproduced branch for
    /// branch (including the oracle's own quirks — see the per-branch notes).
    /// `edge_count == -1` means "no member-count filter" (the API's `Members`
    /// default); `limit` is the API-validated 1..100 page size. The cursor is
    /// built from the *last included* group (the oracle's `groupConvertRows`),
    /// unlike the edge listings' first-excluded cursor.
    pub fn list_groups(
        &self,
        name: &str,
        lang_tag: &str,
        open: Option<bool>,
        edge_count: i32,
        limit: usize,
        cursor: &str,
    ) -> Result<GroupListPage, GroupError> {
        let s = self.state.lock().unwrap();
        // The name filter cannot combine with any other filter.
        if !name.is_empty() && (!lang_tag.is_empty() || open.is_some() || edge_count > -1) {
            return Err(GroupError::InvalidFilterCombination);
        }
        // The oracle trims leading '%' and ' ' chars off the name pattern
        // before the ILIKE (so "%foo%" becomes "foo%").
        let name_pat = name.trim_start_matches(['%', ' ']);
        let cur = if cursor.is_empty() {
            None
        } else {
            let bytes = b64url_decode(cursor).ok_or(GroupError::InvalidCursor)?;
            Some(
                serde_json::from_slice::<GroupListCursor>(&bytes)
                    .map_err(|_| GroupError::InvalidCursor)?,
            )
        };

        let all: Vec<&Group> = s.groups.values().collect();
        let mut v: Vec<&Group> = all;

        // Each branch: filter (+ cursor condition) then the branch's ORDER BY.
        if !name.is_empty() {
            // Name-only ILIKE; `name > cursor.name`; ORDER BY name ASC.
            v.retain(|g| ilike_match(&g.name, name_pat));
            if let Some(c) = &cur {
                v.retain(|g| g.name > c.name);
            }
            v.sort_by(|a, b| a.name.cmp(&b.name));
        } else if open.is_some() && !lang_tag.is_empty() && edge_count > -1 {
            // open + lang + edgeCount; cursor tuple (state,lang,edge_count,id)
            // < cursor; ORDER BY state,lang,edge_count,id all DESC.
            let st = branch_state(open);
            v.retain(|g| group_state(g) == st && g.lang_tag == lang_tag && g.edge_count <= edge_count);
            if let Some(c) = &cur {
                let (cs, cl, ce, cid) = (cursor_group_state(c), c.lang.as_str(), c.edge_count, c.id.as_str());
                v.retain(|g| {
                    (group_state(g), g.lang_tag.as_str(), g.edge_count, g.id.as_str()) < (cs, cl, ce, cid)
                });
            }
            v.sort_by(|a, b| {
                group_state(b)
                    .cmp(&group_state(a))
                    .then(b.lang_tag.cmp(&a.lang_tag))
                    .then(b.edge_count.cmp(&a.edge_count))
                    .then(b.id.cmp(&a.id))
            });
        } else if open.is_some() && !lang_tag.is_empty() {
            // open + lang; the oracle's ORDER BY is state,edge_count,lang,id
            // DESC but its cursor tuple is (state,lang,edge_count,id) > cursor
            // — an internal inconsistency reproduced faithfully here.
            let st = branch_state(open);
            v.retain(|g| group_state(g) == st && g.lang_tag == lang_tag);
            if let Some(c) = &cur {
                let (cs, cl, ce, cid) = (cursor_group_state(c), c.lang.as_str(), c.edge_count, c.id.as_str());
                v.retain(|g| {
                    (group_state(g), g.lang_tag.as_str(), g.edge_count, g.id.as_str()) > (cs, cl, ce, cid)
                });
            }
            v.sort_by(|a, b| {
                group_state(b)
                    .cmp(&group_state(a))
                    .then(b.edge_count.cmp(&a.edge_count))
                    .then(b.lang_tag.cmp(&a.lang_tag))
                    .then(b.id.cmp(&a.id))
            });
        } else if open.is_some() && edge_count > -1 {
            // open + edgeCount; cursor tuple (state,edge_count,lang,id) <
            // cursor; ORDER BY state,edge_count,lang,id all DESC.
            let st = branch_state(open);
            v.retain(|g| group_state(g) == st && g.edge_count <= edge_count);
            if let Some(c) = &cur {
                let (cs, ce, cl, cid) = (cursor_group_state(c), c.edge_count, c.lang.as_str(), c.id.as_str());
                v.retain(|g| {
                    (group_state(g), g.edge_count, g.lang_tag.as_str(), g.id.as_str()) < (cs, ce, cl, cid)
                });
            }
            v.sort_by(|a, b| {
                group_state(b)
                    .cmp(&group_state(a))
                    .then(b.edge_count.cmp(&a.edge_count))
                    .then(b.lang_tag.cmp(&a.lang_tag))
                    .then(b.id.cmp(&a.id))
            });
        } else if !lang_tag.is_empty() && edge_count > -1 {
            // lang + edgeCount; cursor tuple (lang,edge_count,id) < cursor;
            // ORDER BY lang,edge_count,id all DESC.
            v.retain(|g| g.lang_tag == lang_tag && g.edge_count <= edge_count);
            if let Some(c) = &cur {
                let (cl, ce, cid) = (c.lang.as_str(), c.edge_count, c.id.as_str());
                v.retain(|g| (g.lang_tag.as_str(), g.edge_count, g.id.as_str()) < (cl, ce, cid));
            }
            v.sort_by(|a, b| {
                b.lang_tag
                    .cmp(&a.lang_tag)
                    .then(b.edge_count.cmp(&a.edge_count))
                    .then(b.id.cmp(&a.id))
            });
        } else if !lang_tag.is_empty() {
            // lang only; cursor tuple (lang,edge_count,id) > cursor; ORDER BY
            // lang,edge_count,id all ASC.
            v.retain(|g| g.lang_tag == lang_tag);
            if let Some(c) = &cur {
                let (cl, ce, cid) = (c.lang.as_str(), c.edge_count, c.id.as_str());
                v.retain(|g| (g.lang_tag.as_str(), g.edge_count, g.id.as_str()) > (cl, ce, cid));
            }
            v.sort_by(|a, b| {
                a.lang_tag
                    .cmp(&b.lang_tag)
                    .then(a.edge_count.cmp(&b.edge_count))
                    .then(a.id.cmp(&b.id))
            });
        } else if edge_count > -1 {
            // edgeCount only; cursor tuple (edge_count,update_time,id) <
            // cursor; ORDER BY edge_count,update_time,id all DESC.
            v.retain(|g| g.edge_count <= edge_count);
            if let Some(c) = &cur {
                let (ce, cut, cid) = (c.edge_count, c.update_time, c.id.as_str());
                v.retain(|g| (g.edge_count, g.update_time, g.id.as_str()) < (ce, cut, cid));
            }
            v.sort_by(|a, b| {
                b.edge_count
                    .cmp(&a.edge_count)
                    .then(b.update_time.cmp(&a.update_time))
                    .then(b.id.cmp(&a.id))
            });
        } else if open.is_some() {
            // open only; cursor tuple (update_time,edge_count,id) > cursor;
            // ORDER BY update_time,edge_count,id all ASC.
            let st = branch_state(open);
            v.retain(|g| group_state(g) == st);
            if let Some(c) = &cur {
                let (cut, ce, cid) = (c.update_time, c.edge_count, c.id.as_str());
                v.retain(|g| (g.update_time, g.edge_count, g.id.as_str()) > (cut, ce, cid));
            }
            v.sort_by(|a, b| {
                a.update_time
                    .cmp(&b.update_time)
                    .then(a.edge_count.cmp(&b.edge_count))
                    .then(a.id.cmp(&b.id))
            });
        } else {
            // No filter; cursor tuple (update_time,edge_count,id) > cursor;
            // ORDER BY update_time,edge_count,id all ASC.
            if let Some(c) = &cur {
                let (cut, ce, cid) = (c.update_time, c.edge_count, c.id.as_str());
                v.retain(|g| (g.update_time, g.edge_count, g.id.as_str()) > (cut, ce, cid));
            }
            v.sort_by(|a, b| {
                a.update_time
                    .cmp(&b.update_time)
                    .then(a.edge_count.cmp(&b.edge_count))
                    .then(a.id.cmp(&b.id))
            });
        }

        // The oracle fetches limit+1 rows; overflow (a cursor) iff more than
        // `limit` matches, with the cursor built from the last included group.
        let total = v.len();
        let out: Vec<Group> = v.into_iter().take(limit).cloned().collect();
        let out_cursor = if total > limit && !out.is_empty() {
            let last = &out[out.len() - 1];
            b64url_encode(&serde_json::to_vec(&group_list_cursor(last)).unwrap_or_default())
        } else {
            String::new()
        };
        Ok(GroupListPage { groups: out, cursor: out_cursor })
    }
}

/// The edge-listing cursor (the oracle's `edgeListCursor{State, Position}`),
/// base64url(JSON)-encoded (house divergence from gob).
#[derive(Serialize, Deserialize)]
struct EdgeListCursor {
    state: i64,
    position: i64,
}

/// The group-listing cursor (the oracle's `groupListCursor`), base64url(JSON).
/// `update_time` is the group's update time in the house's seconds unit (the
/// oracle stores Unix nanos); the cursor is opaque and self-consistent, so the
/// unit does not affect pagination.
#[derive(Serialize, Deserialize)]
struct GroupListCursor {
    lang: String,
    edge_count: i32,
    id: String,
    open: bool,
    name: String,
    update_time: i64,
}

/// Decode + validate an edge-listing cursor, applying the oracle's cursor /
/// filter mismatch check (a cursor whose state differs from an explicit state
/// filter is invalid).
fn decode_edge_cursor(
    cursor: &str,
    state: Option<i32>,
) -> Result<Option<EdgeListCursor>, GroupError> {
    if cursor.is_empty() {
        return Ok(None);
    }
    let bytes = b64url_decode(cursor).ok_or(GroupError::InvalidCursor)?;
    let c: EdgeListCursor =
        serde_json::from_slice(&bytes).map_err(|_| GroupError::InvalidCursor)?;
    if let Some(st) = state {
        if st as i64 != c.state {
            return Err(GroupError::InvalidCursor);
        }
    }
    Ok(Some(c))
}

fn encode_edge_cursor(c: &EdgeListCursor) -> String {
    b64url_encode(&serde_json::to_vec(c).unwrap_or_default())
}

/// The open/closed state a group occupies in the `groups.state` column (the
/// oracle's `sqlMapper` open derivation).
fn group_state(g: &Group) -> i32 {
    if g.open {
        GROUP_STATE_OPEN
    } else {
        GROUP_STATE_CLOSED
    }
}

/// The `groups.state` a `ListGroups` open/closed filter param selects.
fn branch_state(open: Option<bool>) -> i32 {
    if open == Some(false) {
        GROUP_STATE_CLOSED
    } else {
        GROUP_STATE_OPEN
    }
}

/// The state encoded in a group-listing cursor (the oracle's
/// `groupListCursor.GetState()`).
fn cursor_group_state(c: &GroupListCursor) -> i32 {
    if c.open {
        GROUP_STATE_OPEN
    } else {
        GROUP_STATE_CLOSED
    }
}

/// Build the group-listing cursor from the last included group.
fn group_list_cursor(g: &Group) -> GroupListCursor {
    GroupListCursor {
        lang: g.lang_tag.clone(),
        edge_count: g.edge_count,
        id: g.id.clone(),
        open: g.open,
        name: g.name.clone(),
        update_time: g.update_time,
    }
}

/// A case-insensitive SQL `ILIKE` matcher supporting the `%` (any run) and `_`
/// (any single char) wildcards, over the pattern the oracle produced after
/// trimming leading `%`/` ` chars. Divergence: case folding is ASCII-ish
/// (Rust's `to_lowercase`) rather than Postgres's full ICU collation.
fn ilike_match(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut restore = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '_' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '%' {
            star = Some(pi);
            pi += 1;
            restore = ti;
        } else if let Some(sp) = star {
            pi = sp + 1;
            restore += 1;
            ti = restore;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '%' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A username lookup recognising the test users (stands in for the
    /// oracle's `SELECT username FROM users`).
    fn known_username(user_id: &str) -> Option<String> {
        match user_id {
            "alice" | "bob" | "carol" | "dave" | "erin" => Some(user_id.to_string()),
            _ => None,
        }
    }

    fn user_exists(user_id: &str) -> bool {
        known_username(user_id).is_some()
    }

    fn create_group(
        store: &GroupStore,
        creator: &str,
        name: &str,
        open: bool,
        max_count: i32,
        now: i64,
    ) -> Group {
        store
            .create(creator, creator, name, "en", "", "", "", open, max_count, now)
            .unwrap_or_else(|e| panic!("create {name}: {e}"))
    }

    #[test]
    fn create_seeds_superadmin_and_unique_name() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        assert_eq!(g.edge_count, 1);
        assert_eq!(g.creator_id, "alice");
        // The creator carries a superadmin edge (both directions collapse to
        // one row in the group→user listing).
        let page = store.list_group_users(&g.id, 0, None, "", &user_exists).unwrap();
        assert_eq!(page.users.len(), 1);
        assert_eq!(page.users[0].user_id, "alice");
        assert_eq!(page.users[0].state, GROUP_SUPERADMIN);
        // The unique-name guard rejects a duplicate.
        assert_eq!(
            store
                .create("bob", "bob", "Alpha", "en", "", "", "", true, 10, 101)
                .unwrap_err(),
            GroupError::GroupNameInUse
        );
    }

    #[test]
    fn join_open_becomes_member_closed_requests() {
        let store = GroupStore::new();
        // Open group: join → member (state 2), count bump, no notification
        // (the oracle sends a channel message, not a notification, here).
        let open_g = create_group(&store, "alice", "Open", true, 10, 100);
        let notes = store.join(&open_g.id, "bob", "bob", 101).unwrap();
        assert!(notes.is_empty());
        let page = store
            .list_group_users(&open_g.id, 0, Some(GROUP_MEMBER), "", &user_exists)
            .unwrap();
        assert_eq!(page.users.len(), 1);
        assert_eq!(page.users[0].user_id, "bob");
        assert_eq!(page.users[0].state, GROUP_MEMBER);

        // Closed group: join → join request (state 3) + admin notification,
        // no count bump.
        let closed_g = create_group(&store, "alice", "Closed", false, 10, 100);
        let notes = store.join(&closed_g.id, "bob", "bob", 101).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].to, "alice");
        assert_eq!(notes[0].code, NOTIF_GROUP_JOIN_REQUEST);
        let page = store
            .list_group_users(&closed_g.id, 0, Some(GROUP_JOIN_REQUEST), "", &user_exists)
            .unwrap();
        assert_eq!(page.users.len(), 1);
        assert_eq!(page.users[0].user_id, "bob");
    }

    #[test]
    fn list_group_users_default_window_hides_banned() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        store
            .add_users(&g.id, "alice", &["bob".to_string()], 101, &known_username)
            .unwrap();
        store
            .remove_users(&g.id, "alice", &["bob".to_string()], true, 102, &known_username)
            .unwrap();
        // bob is banned (state 4): the default 0..3 window hides him.
        let page = store.list_group_users(&g.id, 0, None, "", &user_exists).unwrap();
        assert_eq!(page.users.len(), 1);
        assert_eq!(page.users[0].user_id, "alice");
        // An explicit state=4 filter reveals the banned user.
        let page = store
            .list_group_users(&g.id, 0, Some(GROUP_BANNED), "", &user_exists)
            .unwrap();
        assert_eq!(page.users.len(), 1);
        assert_eq!(page.users[0].user_id, "bob");
        assert_eq!(page.users[0].state, GROUP_BANNED);
    }

    #[test]
    fn list_group_users_cursor_pagination() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        store
            .add_users(
                &g.id,
                "alice",
                &["bob".to_string(), "carol".to_string(), "dave".to_string()],
                101,
                &known_username,
            )
            .unwrap();
        // Ordering (state, position): alice (0), then bob/carol/dave (2).
        let page1 = store.list_group_users(&g.id, 2, None, "", &user_exists).unwrap();
        assert_eq!(page1.users.len(), 2);
        assert_eq!(page1.users[0].user_id, "alice");
        assert_eq!(page1.users[1].user_id, "bob");
        assert!(!page1.cursor.is_empty());
        let page2 = store.list_group_users(&g.id, 2, None, &page1.cursor, &user_exists).unwrap();
        assert_eq!(page2.users.len(), 2);
        assert_eq!(page2.users[0].user_id, "carol");
        assert_eq!(page2.users[1].user_id, "dave");
        assert!(page2.cursor.is_empty());
    }

    #[test]
    fn list_user_groups_returns_membership_ordered() {
        let store = GroupStore::new();
        let g1 = create_group(&store, "alice", "Alpha", true, 10, 100);
        let g2 = create_group(&store, "bob", "Beta", true, 10, 101);
        store
            .add_users(&g1.id, "alice", &["bob".to_string()], 102, &known_username)
            .unwrap();
        // bob: superadmin of g2 (state 0), member of g1 (state 2). Ordered
        // (state, position) → g2 first.
        let page = store.list_user_groups("bob", 10, None, "").unwrap();
        assert_eq!(page.groups.len(), 2);
        assert_eq!(page.groups[0].group.id, g2.id);
        assert_eq!(page.groups[0].state, GROUP_SUPERADMIN);
        assert_eq!(page.groups[1].group.id, g1.id);
        assert_eq!(page.groups[1].state, GROUP_MEMBER);
    }

    #[test]
    fn list_groups_name_filter_and_open_branch() {
        let store = GroupStore::new();
        create_group(&store, "alice", "Alpha Squad", true, 10, 100);
        create_group(&store, "bob", "alpha betas", true, 10, 101);
        create_group(&store, "carol", "Gamma", false, 10, 102);
        // Name filter: case-insensitive ILIKE. A bare "alpha" matches only an
        // exact name, so the prefix wildcard "alpha%" is what matches both.
        let page = store.list_groups("alpha", "", None, -1, 10, "").unwrap();
        assert_eq!(page.groups.len(), 0); // no group is named exactly "alpha"
        let page = store.list_groups("alpha%", "", None, -1, 10, "").unwrap();
        assert_eq!(page.groups.len(), 2);
        // Ordered by name ASC (byte order puts "Alpha Squad" before "alpha betas").
        assert_eq!(page.groups[0].name, "Alpha Squad");
        assert_eq!(page.groups[1].name, "alpha betas");
        // open=true → only the two open groups.
        let page = store.list_groups("", "", Some(true), -1, 10, "").unwrap();
        assert_eq!(page.groups.len(), 2);
        // The name filter cannot combine with another filter.
        assert_eq!(
            store.list_groups("alpha", "en", None, -1, 10, "").unwrap_err(),
            GroupError::InvalidFilterCombination
        );
    }

    #[test]
    fn list_groups_default_branch_pagination() {
        let store = GroupStore::new();
        for i in 0..5 {
            create_group(&store, "alice", &format!("Group{}", i), true, 10, 100 + i);
        }
        // Default branch orders by (update_time, edge_count, id) ASC; the
        // distinct create times make the order Group0..Group4.
        let page1 = store.list_groups("", "", None, -1, 2, "").unwrap();
        assert_eq!(page1.groups.len(), 2);
        assert!(!page1.cursor.is_empty());
        let page2 = store.list_groups("", "", None, -1, 2, &page1.cursor).unwrap();
        assert_eq!(page2.groups.len(), 2);
        let page3 = store.list_groups("", "", None, -1, 2, &page2.cursor).unwrap();
        assert_eq!(page3.groups.len(), 1);
        assert!(page3.cursor.is_empty());
        // Across the three pages every group appears exactly once.
        let mut ids: Vec<String> = page1
            .groups
            .iter()
            .chain(page2.groups.iter())
            .chain(page3.groups.iter())
            .map(|g| g.id.clone())
            .collect();
        ids.sort();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before);
        assert_eq!(ids.len(), 5);
    }

    #[test]
    fn ban_kick_missing_group_denied_at_caller_check() {
        let store = GroupStore::new();
        // A missing group means the caller carries no edge, and BOTH the oracle
        // ban and kick check caller permission before any group-existence logic
        // — so both deny here. (Kick's ErrGroupNotFound pre-check and ban's
        // inline EXISTS-guard silent success are only reachable in the
        // anomalous edge-without-group case, which referential integrity rules
        // out; the code still mirrors them faithfully.)
        assert_eq!(
            store
                .remove_users("g_nope", "alice", &["bob".to_string()], false, 100, &known_username)
                .unwrap_err(),
            GroupError::PermissionDenied
        );
        assert_eq!(
            store
                .remove_users("g_nope", "alice", &["bob".to_string()], true, 100, &known_username)
                .unwrap_err(),
            GroupError::PermissionDenied
        );
    }

    #[test]
    fn ban_converts_membership_and_kick_removes() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        store
            .add_users(&g.id, "alice", &["bob".to_string(), "carol".to_string()], 101, &known_username)
            .unwrap();
        // Kick carol → removed entirely (no edge).
        let kicked = store
            .remove_users(&g.id, "alice", &["carol".to_string()], false, 102, &known_username)
            .unwrap();
        assert_eq!(kicked, vec!["carol".to_string()]);
        let page = store
            .list_group_users(&g.id, 0, Some(GROUP_MEMBER), "", &user_exists)
            .unwrap();
        assert_eq!(page.users.len(), 1); // only bob
        // Ban bob → state-4 edge.
        let banned = store
            .remove_users(&g.id, "alice", &["bob".to_string()], true, 103, &known_username)
            .unwrap();
        assert_eq!(banned, vec!["bob".to_string()]);
        let page = store
            .list_group_users(&g.id, 0, Some(GROUP_BANNED), "", &user_exists)
            .unwrap();
        assert_eq!(page.users.len(), 1);
        assert_eq!(page.users[0].user_id, "bob");
    }

    #[test]
    fn cursor_state_filter_mismatch_is_invalid() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        store
            .add_users(&g.id, "alice", &["bob".to_string(), "carol".to_string()], 101, &known_username)
            .unwrap();
        let page = store
            .list_group_users(&g.id, 1, Some(GROUP_MEMBER), "", &user_exists)
            .unwrap();
        assert!(!page.cursor.is_empty());
        // Reusing a state-2 cursor under a state-0 filter → mismatch.
        assert_eq!(
            store
                .list_group_users(&g.id, 1, Some(GROUP_SUPERADMIN), &page.cursor, &user_exists)
                .unwrap_err(),
            GroupError::InvalidCursor
        );
        // A garbage cursor is invalid.
        assert_eq!(
            store
                .list_group_users(&g.id, 1, None, "not-a-cursor!!", &user_exists)
                .unwrap_err(),
            GroupError::InvalidCursor
        );
    }

    #[test]
    fn update_and_delete_lifecycle() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        // No fields given → NoUpdateOps.
        assert_eq!(
            store.update(&g.id, "alice", None, None, None, None, None, None, None, 101),
            Err(GroupError::NoUpdateOps)
        );
        // A member (state 2) cannot update.
        store
            .add_users(&g.id, "alice", &["bob".to_string()], 101, &known_username)
            .unwrap();
        assert_eq!(
            store.update(&g.id, "bob", Some("NewName"), None, None, None, None, None, None, 102),
            Err(GroupError::PermissionDenied)
        );
        // The superadmin renames; the name index follows.
        store
            .update(&g.id, "alice", Some("Renamed"), None, None, None, None, None, None, 102)
            .unwrap();
        let page = store.list_groups("Renamed", "", None, -1, 10, "").unwrap();
        assert_eq!(page.groups.len(), 1);
        // The old name is freed for reuse.
        assert!(store.create("erin", "erin", "Alpha", "en", "", "", "", true, 10, 103).is_ok());
        // Only a superadmin may delete.
        assert_eq!(store.delete(&g.id, "bob"), Err(GroupError::PermissionDenied));
        store.delete(&g.id, "alice").unwrap();
        // Re-deleting the now-missing group: alice no longer carries an edge,
        // so the oracle's permission check fires first → PermissionDenied.
        // (The "missing group is a silent success" branch only applies to the
        // anomalous edge-without-group case, which referential integrity rules
        // out.)
        assert_eq!(
            store.delete(&g.id, "alice").unwrap_err(),
            GroupError::PermissionDenied
        );
    }

    #[test]
    fn last_superadmin_cannot_leave_but_can_be_deleted() {
        let store = GroupStore::new();
        let g = create_group(&store, "alice", "Alpha", true, 10, 100);
        // alice is the sole member: leaving converts to a deletion.
        store.leave(&g.id, "alice", 101).unwrap();
        let page = store.list_groups("", "", None, -1, 10, "").unwrap();
        assert!(page.groups.is_empty());
    }
}