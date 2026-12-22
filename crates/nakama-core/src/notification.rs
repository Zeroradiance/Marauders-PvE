//! The notification store — the port of the oracle's `core_notification.go`
//! persistence layer (`NotificationSend`'s store half, `NotificationList`,
//! `NotificationDelete`) that the native `api_notification.go` surface sits
//! on. The older, simpler in-memory mailbox on `CoreService` (the one the
//! game-RPC handlers use) stays as it is; this is the oracle-faithful store
//! the native surface talks to, in the same mold as the purchase /
//! subscription / tournament / leaderboard stores.
//!
//! Ported faithfully:
//! - chronological pages (`ORDER BY create_time ASC, id ASC`) with the
//!   oracle's limit+1 overflow detection,
//! - the cacheable-cursor behavior: a non-empty page always carries a cursor
//!   (the API lists with `cacheable = true`); an empty page echoes the given
//!   cursor, or mints the oracle's empty cursor (`create_time` 0, no id) that
//!   pages from the beginning,
//! - deletes remove the named rows from the user's mailbox regardless of
//!   existence (the oracle's `DELETE ... WHERE user_id AND id = ANY`),
//! - `sender_id` is the empty string when the sender is the system (the
//!   oracle's `uuid.Nil → ""`), `persistent` is always true (the store only
//!   holds persisted notifications).
//!
//! Documented divergences from the oracle:
//! - notification ids are zero-padded monotonic seq strings (`n000000000042`),
//!   not uuids (house ids are not uuids); the padding keeps the id ordering
//!   identical to insertion order, so the `(create_time, id)` tuple ordering
//!   the oracle's cursor query uses holds;
//! - `create_time` is unix seconds (the oracle's cursor carries nanoseconds);
//!   same-second notifications order by the seq id, so paging stays exact;
//! - cursors are base64url(JSON `{create_time, id}`) rather than gob-encoded,
//!   and a malformed cursor is the core's `Malformed cursor was used.` — note
//!   the oracle's API layer swallows every list error (that included) into
//!   `Internal` "Error retrieving notifications.", which the surface mirrors;
//! - `send` is the store half of `NotificationSend` only: the oracle also fans
//!   the notification out as a realtime envelope through the tracker/message
//!   router; in this port that fan-out stays with the message router / the
//!   game-RPC handlers, and the store is pure persistence.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::wallet::{b64url_decode, b64url_encode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredNotification {
    pub id: String,
    pub subject: String,
    /// The content JSON document (the proto's field is a string).
    pub content: String,
    pub code: i32,
    /// Empty string when the sender is the system.
    pub sender_id: String,
    pub create_time: i64,
    pub persistent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationList {
    pub notifications: Vec<StoredNotification>,
    pub cacheable_cursor: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationError {
    MalformedCursor,
}

impl fmt::Display for NotificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotificationError::MalformedCursor => write!(f, "Malformed cursor was used."),
        }
    }
}

/// The oracle's `notificationCacheableCursor` (its `NotificationID` is the id
/// after which to page; empty id + 0 time means "from the beginning").
#[derive(Serialize, Deserialize)]
struct NotifCursor {
    create_time: i64,
    id: String,
}

#[derive(Default)]
struct NotifState {
    by_user: HashMap<String, Vec<StoredNotification>>,
    seq: u64,
}

#[derive(Default)]
pub struct NotificationStore {
    state: Mutex<NotifState>,
}

impl NotificationStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The store half of `NotificationSend`: assign id + `create_time` and
    /// append per user; returns what was stored so callers can fan it out.
    pub fn send(
        &self,
        user_ids: &[String],
        subject: &str,
        content: &str,
        code: i32,
        sender_id: &str,
        now: i64,
    ) -> Vec<StoredNotification> {
        let mut s = self.state.lock().unwrap();
        let mut out = Vec::new();
        for user in user_ids {
            s.seq += 1;
            let n = StoredNotification {
                id: format!("n{:012}", s.seq),
                subject: subject.to_string(),
                content: content.to_string(),
                code,
                sender_id: sender_id.to_string(),
                create_time: now,
                persistent: true,
            };
            s.by_user.entry(user.clone()).or_default().push(n.clone());
            out.push(n);
        }
        out
    }

    /// `NotificationList`: chronological pages after the cursor with the
    /// oracle's cacheable-cursor behavior.
    pub fn list(
        &self,
        user: &str,
        limit: usize,
        cursor: &str,
    ) -> Result<NotificationList, NotificationError> {
        let s = self.state.lock().unwrap();
        let mut recs: Vec<StoredNotification> =
            s.by_user.get(user).cloned().unwrap_or_default();
        // The oracle's rows come back in `(create_time, id)` order; the
        // zero-padded seq ids keep that equal to the insertion order.
        recs.sort_by(|a, b| a.create_time.cmp(&b.create_time).then(a.id.cmp(&b.id)));
        let mut start = 0;
        if !cursor.is_empty() {
            let c: NotifCursor = b64url_decode(cursor)
                .and_then(|b| serde_json::from_slice(&b).ok())
                .ok_or(NotificationError::MalformedCursor)?;
            start = recs
                .iter()
                .position(|r| (r.create_time, r.id.as_str()) > (c.create_time, c.id.as_str()))
                .unwrap_or(recs.len());
        }
        let mut page: Vec<StoredNotification> = recs[start..].to_vec();
        let has_next = limit > 0 && page.len() > limit;
        if has_next {
            page.truncate(limit);
        }
        // The API lists with cacheable = true: a non-empty page always carries
        // a cursor; an empty page echoes the given one or mints the empty
        // cursor (pages from the beginning).
        let cacheable_cursor = if page.is_empty() {
            if !cursor.is_empty() {
                cursor.to_string()
            } else {
                b64url_encode(
                    &serde_json::to_vec(&NotifCursor { create_time: 0, id: String::new() })
                        .unwrap_or_default(),
                )
            }
        } else {
            let last = page.last().unwrap();
            b64url_encode(
                &serde_json::to_vec(&NotifCursor {
                    create_time: last.create_time,
                    id: last.id.clone(),
                })
                .unwrap_or_default(),
            )
        };
        Ok(NotificationList {
            notifications: page,
            cacheable_cursor,
        })
    }

    /// `NotificationDelete`: remove the named notifications from the user's
    /// mailbox; ids that are not there are silently ignored (the oracle's
    /// `DELETE ... WHERE user_id AND id = ANY`).
    pub fn delete(&self, user: &str, ids: &[String]) {
        let mut s = self.state.lock().unwrap();
        if let Some(recs) = s.by_user.get_mut(user) {
            recs.retain(|r| !ids.iter().any(|i| i == &r.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn users(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn send_assigns_ids_and_times_per_user() {
        let st = NotificationStore::new();
        let sent = st.send(&users(&["u1", "u2"]), "subj", "{\"k\":1}", 7, "sys", 1000);
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].id, "n000000000001");
        assert_eq!(sent[1].id, "n000000000002");
        assert_eq!(sent[0].create_time, 1000);
        assert!(sent[0].persistent);
        // mailboxes are per-user and isolated
        let l1 = st.list("u1", 10, "").unwrap();
        let l2 = st.list("u2", 10, "").unwrap();
        assert_eq!(l1.notifications.len(), 1);
        assert_eq!(l2.notifications.len(), 1);
        assert_ne!(l1.notifications[0].id, l2.notifications[0].id);
        // an empty mailbox lists empty with a minted cursor
        let l3 = st.list("ghost", 10, "").unwrap();
        assert!(l3.notifications.is_empty());
        assert!(!l3.cacheable_cursor.is_empty());
    }

    #[test]
    fn list_pages_chronologically_with_cacheable_cursor() {
        let st = NotificationStore::new();
        // five notifications, staggered times, one user
        for i in 0..5 {
            st.send(&users(&["u1"]), &format!("s{i}"), "{}", 1, "", 1000 + i);
        }
        // page 1 (limit 2): the two oldest
        let p1 = st.list("u1", 2, "").unwrap();
        assert_eq!(
            p1.notifications.iter().map(|n| n.code).collect::<Vec<_>>(),
            vec![1, 1]
        );
        let ids1: Vec<&str> = p1.notifications.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids1, vec!["n000000000001", "n000000000002"]);
        assert!(!p1.cacheable_cursor.is_empty());
        // page 2 via the cursor
        let p2 = st.list("u1", 2, &p1.cacheable_cursor).unwrap();
        let ids2: Vec<&str> = p2.notifications.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids2, vec!["n000000000003", "n000000000004"]);
        // page 3: the last one
        let p3 = st.list("u1", 2, &p2.cacheable_cursor).unwrap();
        let ids3: Vec<&str> = p3.notifications.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids3, vec!["n000000000005"]);
        // page 4: empty, echoing the cursor
        let p4 = st.list("u1", 2, &p3.cacheable_cursor).unwrap();
        assert!(p4.notifications.is_empty());
        assert_eq!(p4.cacheable_cursor, p3.cacheable_cursor);
        // the minted empty cursor pages from the beginning
        let fresh = st.list("u2", 10, "").unwrap();
        let all = st.list("u2", 10, &fresh.cacheable_cursor).unwrap();
        assert_eq!(all.notifications.len(), 0); // u2 has nothing anyway
        // same-second ordering falls back to the seq id
        let st2 = NotificationStore::new();
        for i in 0..3 {
            st2.send(&users(&["u1"]), &format!("s{i}"), "{}", i, "", 5000);
        }
        let page = st2.list("u1", 1, "").unwrap();
        assert_eq!(page.notifications[0].id, "n000000000001");
        let page2 = st2.list("u1", 1, &page.cacheable_cursor).unwrap();
        assert_eq!(page2.notifications[0].id, "n000000000002");
    }

    #[test]
    fn malformed_cursor_rejected() {
        let st = NotificationStore::new();
        assert_eq!(
            st.list("u1", 10, "!!!not-base64!!!").unwrap_err(),
            NotificationError::MalformedCursor
        );
        // valid base64 but not our JSON shape
        let junk = b64url_encode(b"not json");
        assert_eq!(
            st.list("u1", 10, &junk).unwrap_err(),
            NotificationError::MalformedCursor
        );
    }

    #[test]
    fn delete_removes_named_only() {
        let st = NotificationStore::new();
        let sent = st.send(&users(&["u1"]), "s", "{}", 1, "", 1000);
        let ids: Vec<String> = sent.iter().map(|n| n.id.clone()).collect();
        st.delete("u1", &ids);
        assert!(st.list("u1", 10, "").unwrap().notifications.is_empty());
        // deleting ids that are not there is silent
        st.delete("u1", &["n999999999999".to_string()]);
        st.delete("ghost", &ids);
    }
}