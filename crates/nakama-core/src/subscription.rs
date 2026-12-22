//! nakama-core `subscription` — the port of the oracle's
//! `core_subscription.go` store layer: the `subscription` table's
//! reconciliation engine (`upsertSubscription` with its SELECT-FOR-UPDATE
//! other-store rule, the Apple refund-of-an-earlier-period keep, the SQL
//! refund `CASE`, and the stored-user-wins update path), the unified
//! `ValidateSubscription` dispatch over the shared IAP provider registry,
//! `GetSubscriptionByProductId`, `getSubscriptionByOriginalTransactionId`,
//! `ListSubscriptions` cursor paging, and the two pure notification-type
//! mappings (`appleSubscriptionNotificationType`,
//! `googleSubscriptionNotificationType`).
//!
//! The per-store network validators (`ValidateSubscriptionApple` JWS +
//! legacy verifyReceipt, `ValidateSubscriptionGoogle`) and the HTTP
//! notification handlers (`appleNotificationHandler` v2,
//! `googleNotificationHandler` RTDN, `iapProviderNotificationHandler`) talk
//! to Apple/Google/Huawei/Facebook/Samsung over HTTPS with store credentials
//! and call back into store APIs (e.g. `GetSubscriptionV2Google`). This
//! port's offline/self-hosted stance (the same precedent as `nakama-auth`'s
//! Steam port and `purchase.rs`): provider validation runs in offline-trust
//! mode — the client-presented subscription list is parsed and stored — and
//! real store verification plus the notification endpoints stay parked
//! items. The pure notification-type mappings are ported ahead of them so
//! the parked HTTP layer keeps the oracle's hook-shape documented.
//!
//! Divergences (house style: documented, not hidden):
//! - `create_time`/`update_time` are monotonic sequence numbers (the
//!   oracle's `now()` timestamptz defaults).
//! - Cursors are base64url(JSON) (the oracle's gob), same transport as the
//!   wallet ledger and the purchase list.
//! - Paging boundaries follow the wallet's clean uniform rule (same
//!   divergence as `purchase.rs`): `next` exists iff rows older than the
//!   page's oldest do, `prev` iff rows newer than the page's newest do.
//!   The oracle's prev-direction walk (ASC query, then a next/prev cursor
//!   swap plus page reversal) is replaced by that rule.
//! - The oracle's no-user cursor predicate compares the row tuple
//!   `(user_id, purchase_time, original_transaction_id)` lexicographically
//!   (user id first) while ordering by `purchase_time` alone — a
//!   tuple/sort mismatch single-user listings never exercise. This port
//!   keeps the sort-consistent tuple `(purchase_time, user_id,
//!   original_transaction_id)` like the purchase list, with that tuple as
//!   the deterministic tiebreak (the oracle's `ORDER BY purchase_time` ties
//!   are unspecified).
//! - Times are unix seconds (the oracle's millisecond-parsed `time.Time`s).
//! - `raw_response`/`raw_notification` are stored as the given text (the
//!   oracle's `to_jsonb` normalisation is not mirrored); an empty raw on
//!   insert stores `"{}"`, matching the oracle's `coalesce(nullif(...),
//!   '{}')`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::purchase::IapRegistryHandle;
use crate::purchase::STORE_APPLE;
use crate::wallet::{b64url_decode, b64url_encode};

/// One input to the upsert engine (`storageSubscription` before the upsert
/// fills in create/update times and the reconciled fields).
#[derive(Debug, Clone, Default)]
pub struct SubscriptionUpsert {
    pub user_id: String,
    pub store: i32,
    pub original_transaction_id: String,
    pub product_id: String,
    /// Unix seconds.
    pub purchase_time: i64,
    pub environment: i32,
    /// Unix seconds; the access deadline the store enforces.
    pub expire_time: i64,
    /// Unix seconds; 0 = no refund.
    pub refund_time: i64,
    pub raw_response: String,
    pub raw_notification: String,
}

/// The stored `subscription` row after an upsert.
#[derive(Debug, Clone)]
pub struct StoredSubscription {
    /// The stored row's user: on the update path the stored user wins (the
    /// SQL update does not set `user_id`, and RETURNING reports the stored
    /// row's user).
    pub user_id: String,
    pub store: i32,
    pub original_transaction_id: String,
    pub product_id: String,
    pub purchase_time: i64,
    /// Monotonic sequence number (the oracle's create_time timestamptz).
    pub create_time: u64,
    /// Monotonic sequence number (the oracle's update_time timestamptz).
    pub update_time: u64,
    pub refund_time: i64,
    pub environment: i32,
    pub expire_time: i64,
    pub raw_response: String,
    pub raw_notification: String,
}

impl StoredSubscription {
    /// The oracle's `storageSubscription.Active()`.
    pub fn active(&self) -> bool {
        self.expire_time > now_secs() && self.refund_time == 0
    }
}

/// The oracle's `api.ValidatedSubscription`, as this port reports it.
#[derive(Debug, Clone, Serialize)]
pub struct ValidatedSubscription {
    pub user_id: String,
    pub product_id: String,
    pub original_transaction_id: String,
    pub store: i32,
    /// Registered provider name for the store code, empty for built-ins
    /// without a registered provider (as the oracle's `registry.GetName`).
    pub provider: String,
    pub purchase_time: i64,
    /// None when the subscription was not stored (validation without
    /// persist, or an other-store conflict).
    pub create_time: Option<u64>,
    pub update_time: Option<u64>,
    pub expire_time: i64,
    pub refund_time: i64,
    pub active: bool,
    pub environment: i32,
    pub provider_response: String,
    pub provider_notification: String,
}

/// The oracle's `api.SubscriptionList`.
#[derive(Debug, Default, Serialize)]
pub struct SubscriptionList {
    pub subscriptions: Vec<ValidatedSubscription>,
    pub next_cursor: Option<String>,
    pub prev_cursor: Option<String>,
}

#[derive(Debug)]
pub enum SubscriptionError {
    /// The original transaction id belongs to another store (the oracle's
    /// `errSubscriptionOwnedByAnotherStore`): the row is not stored.
    OwnedByAnotherStore,
    /// `GetSubscriptionByProductId` with no such row.
    NotFound,
    ProviderNotFound(String),
    /// The provider returned no subscriptions (FailedPrecondition).
    NoSubscriptions,
    /// A provider subscription without an original transaction id
    /// (FailedPrecondition).
    MissingOriginalTransactionId,
    /// The cursor is undecodable, or its filters changed since issued.
    InvalidCursor,
}

impl std::fmt::Display for SubscriptionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SubscriptionError::OwnedByAnotherStore => write!(
                f,
                "subscription original transaction ID belongs to another store"
            ),
            SubscriptionError::NotFound => write!(f, "subscription not found"),
            SubscriptionError::ProviderNotFound(n) => write!(f, "IAP provider not found: {n}"),
            SubscriptionError::NoSubscriptions => {
                write!(f, "invalid receipt: no subscriptions found")
            }
            SubscriptionError::MissingOriginalTransactionId => write!(
                f,
                "invalid receipt: original transaction ID is required"
            ),
            SubscriptionError::InvalidCursor => write!(f, "invalid subscriptions list cursor"),
        }
    }
}

impl std::error::Error for SubscriptionError {}

#[derive(Serialize, Deserialize)]
struct SubscriptionsCursor {
    original_transaction_id: String,
    purchase_time: i64,
    user_id: String,
    is_next: bool,
    after: i64,
    before: i64,
    /// The store filter as the oracle's cursor string it is (empty = none).
    store: String,
}

#[derive(Default)]
struct SubscriptionState {
    by_otid: HashMap<String, StoredSubscription>,
    seq: u64,
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The subscription store: one original-transaction-id-keyed table over the
/// oracle's `subscription`-table semantics, plus a (shareable) provider
/// registry.
pub struct SubscriptionStore {
    state: Mutex<SubscriptionState>,
    registry: Arc<IapRegistryHandle>,
}

impl SubscriptionStore {
    pub fn new() -> Self {
        Self::with_registry(Arc::new(IapRegistryHandle::new()))
    }

    /// Share a provider registry with the purchase store (the oracle's
    /// registry is one module-level global).
    pub fn with_registry(registry: Arc<IapRegistryHandle>) -> Self {
        Self { state: Mutex::new(SubscriptionState::default()), registry }
    }

    pub fn registry(&self) -> Arc<IapRegistryHandle> {
        self.registry.clone()
    }

    pub fn register_provider(&self, name: &str, code: i32) -> Result<(), String> {
        self.registry.register(name, code)
    }

    pub fn provider_names(&self) -> Vec<String> {
        self.registry.names()
    }

    /// The oracle's `upsertSubscription`: reconcile against the stored row,
    /// then insert-or-update, returning the stored row as RETURNING reports
    /// it. The parked notification handlers call this too.
    pub fn record_subscription(
        &self,
        mut sub: SubscriptionUpsert,
    ) -> Result<StoredSubscription, SubscriptionError> {
        let mut st = self.state.lock().unwrap();
        Self::apply_upsert(&mut st, &mut sub)
    }

    fn apply_upsert(
        st: &mut SubscriptionState,
        sub: &mut SubscriptionUpsert,
    ) -> Result<StoredSubscription, SubscriptionError> {
        // Reconcile with the stored subscription: a renewal shares the
        // original transaction ID of the transactions before it.
        if let Some(existing) = st.by_otid.get(&sub.original_transaction_id) {
            if existing.store != sub.store {
                return Err(SubscriptionError::OwnedByAnotherStore);
            }
            if existing.store == STORE_APPLE
                && sub.refund_time != 0
                && sub.expire_time < existing.expire_time
            {
                // A refund of an earlier Apple transaction: keep the newer
                // period, which was paid for separately (the stored expiry
                // may include a billing grace period extension).
                sub.product_id = existing.product_id.clone();
                sub.expire_time = existing.expire_time;
                sub.refund_time = existing.refund_time;
            }
        }
        st.seq += 1;
        let seq = st.seq;
        match st.by_otid.get_mut(&sub.original_transaction_id) {
            None => {
                let row = StoredSubscription {
                    user_id: sub.user_id.clone(),
                    store: sub.store,
                    original_transaction_id: sub.original_transaction_id.clone(),
                    product_id: sub.product_id.clone(),
                    purchase_time: sub.purchase_time,
                    create_time: seq,
                    update_time: seq,
                    refund_time: sub.refund_time,
                    environment: sub.environment,
                    expire_time: sub.expire_time,
                    raw_response: if sub.raw_response.is_empty() {
                        "{}".to_string()
                    } else {
                        sub.raw_response.clone()
                    },
                    raw_notification: if sub.raw_notification.is_empty() {
                        "{}".to_string()
                    } else {
                        sub.raw_notification.clone()
                    },
                };
                st.by_otid.insert(row.original_transaction_id.clone(), row.clone());
                Ok(row)
            }
            Some(existing) => {
                let old_expire = existing.expire_time;
                let old_refund = existing.refund_time;
                // UPDATE SET ...: user_id, purchase_time and environment are
                // not in the SET list, so the stored values win.
                existing.product_id = sub.product_id.clone();
                existing.expire_time = sub.expire_time;
                existing.update_time = seq;
                if !sub.raw_response.is_empty() {
                    existing.raw_response = sub.raw_response.clone();
                }
                if !sub.raw_notification.is_empty() {
                    existing.raw_notification = sub.raw_notification.clone();
                }
                // refund_time CASE: an empty (epoch) refund against a period
                // that is not newer keeps the stored refund; this also holds
                // against a concurrent first insert.
                existing.refund_time = if sub.refund_time == 0 && sub.expire_time <= old_expire {
                    old_refund
                } else {
                    sub.refund_time
                };
                Ok(existing.clone())
            }
        }
    }

    /// The oracle's unified `ValidateSubscription`: dispatch to a registered
    /// provider, store every subscription the provider listed in listed
    /// order (repeats included, so the last entry for an original
    /// transaction ID is the one that stays), and report the last entry for
    /// each original transaction ID in the order the IDs first appeared.
    pub fn validate_subscription(
        &self,
        provider_name: &str,
        user_id: &str,
        payload: &serde_json::Value,
        persist: bool,
    ) -> Result<Vec<ValidatedSubscription>, SubscriptionError> {
        let provider = self
            .registry
            .get(provider_name)
            .ok_or_else(|| SubscriptionError::ProviderNotFound(provider_name.to_string()))?;
        // Offline-trust provider validation (see the module header): the
        // payload carries the subscription list the client presents.
        let mut entries: Vec<SubscriptionUpsert> = match payload.get("subscriptions") {
            Some(serde_json::Value::Array(list)) => list
                .iter()
                .map(|s| SubscriptionUpsert {
                    user_id: user_id.to_string(),
                    store: provider.code,
                    original_transaction_id: s
                        .get("original_transaction_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    product_id: s
                        .get("product_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    purchase_time: s.get("purchase_time").and_then(|v| v.as_i64()).unwrap_or(0),
                    environment: s.get("environment").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                    expire_time: s.get("expire_time").and_then(|v| v.as_i64()).unwrap_or(0),
                    refund_time: s.get("refund_time").and_then(|v| v.as_i64()).unwrap_or(0),
                    raw_response: String::new(),
                    raw_notification: String::new(),
                })
                .collect(),
            _ => Vec::new(),
        };
        if entries.is_empty() {
            return Err(SubscriptionError::NoSubscriptions);
        }
        for entry in &entries {
            if entry.original_transaction_id.is_empty() {
                return Err(SubscriptionError::MissingOriginalTransactionId);
            }
        }
        // Last entry per original transaction ID, in first-appearance order.
        let mut latest_idx: Vec<usize> = Vec::new();
        let mut first_seen: HashMap<String, usize> = HashMap::new();
        for (i, entry) in entries.iter().enumerate() {
            match first_seen.get(&entry.original_transaction_id) {
                Some(prev) => latest_idx[*prev] = i,
                None => {
                    first_seen.insert(entry.original_transaction_id.clone(), latest_idx.len());
                    latest_idx.push(i);
                }
            }
        }
        let mut stored: Vec<Option<StoredSubscription>> = vec![None; entries.len()];
        if persist {
            let mut st = self.state.lock().unwrap();
            for (i, entry) in entries.iter_mut().enumerate() {
                match Self::apply_upsert(&mut st, entry) {
                    Ok(row) => stored[i] = Some(row),
                    // Another store owns this original transaction ID: not
                    // stored, and the report carries no stored state.
                    Err(SubscriptionError::OwnedByAnotherStore) => {}
                    Err(err) => return Err(err),
                }
            }
        }
        let mut out: Vec<ValidatedSubscription> = Vec::with_capacity(latest_idx.len());
        for i in latest_idx {
            let entry = &entries[i];
            match &stored[i] {
                Some(row) => out.push(ValidatedSubscription {
                    user_id: row.user_id.clone(),
                    product_id: row.product_id.clone(),
                    original_transaction_id: row.original_transaction_id.clone(),
                    store: row.store,
                    provider: provider.name.clone(),
                    purchase_time: row.purchase_time,
                    create_time: Some(row.create_time),
                    update_time: Some(row.update_time),
                    expire_time: row.expire_time,
                    refund_time: row.refund_time,
                    active: row.active(),
                    environment: row.environment,
                    provider_response: row.raw_response.clone(),
                    provider_notification: row.raw_notification.clone(),
                }),
                None => out.push(ValidatedSubscription {
                    user_id: entry.user_id.clone(),
                    product_id: entry.product_id.clone(),
                    original_transaction_id: entry.original_transaction_id.clone(),
                    store: entry.store,
                    provider: provider.name.clone(),
                    purchase_time: entry.purchase_time,
                    create_time: None,
                    update_time: None,
                    expire_time: entry.expire_time,
                    refund_time: entry.refund_time,
                    active: entry.expire_time > now_secs() && entry.refund_time == 0,
                    environment: entry.environment,
                    provider_response: entry.raw_response.clone(),
                    provider_notification: String::new(),
                }),
            }
        }
        Ok(out)
    }

    /// The oracle's `GetSubscriptionByProductId`. Quirk mirrored: `active`
    /// here ignores the refund time (unlike `Active()` and the
    /// by-transaction-id getter).
    pub fn get_subscription_by_product_id(
        &self,
        user_id: &str,
        product_id: &str,
    ) -> Result<ValidatedSubscription, SubscriptionError> {
        let st = self.state.lock().unwrap();
        let row = st
            .by_otid
            .values()
            .find(|row| row.user_id == user_id && row.product_id == product_id)
            .ok_or(SubscriptionError::NotFound)?;
        Ok(ValidatedSubscription {
            user_id: row.user_id.clone(),
            product_id: row.product_id.clone(),
            original_transaction_id: row.original_transaction_id.clone(),
            store: row.store,
            provider: self.registry.get_name(row.store).unwrap_or_default(),
            purchase_time: row.purchase_time,
            create_time: Some(row.create_time),
            update_time: Some(row.update_time),
            expire_time: row.expire_time,
            refund_time: row.refund_time,
            active: row.expire_time > now_secs(),
            environment: row.environment,
            provider_response: row.raw_response.clone(),
            provider_notification: row.raw_notification.clone(),
        })
    }

    /// The oracle's `getSubscriptionByOriginalTransactionId`: nil when not
    /// found; `active` requires the expiry ahead and no refund.
    pub fn get_subscription_by_original_transaction_id(
        &self,
        original_transaction_id: &str,
    ) -> Option<ValidatedSubscription> {
        let st = self.state.lock().unwrap();
        let row = st.by_otid.get(original_transaction_id)?;
        Some(ValidatedSubscription {
            user_id: row.user_id.clone(),
            product_id: row.product_id.clone(),
            original_transaction_id: row.original_transaction_id.clone(),
            store: row.store,
            provider: self.registry.get_name(row.store).unwrap_or_default(),
            purchase_time: row.purchase_time,
            create_time: Some(row.create_time),
            update_time: Some(row.update_time),
            expire_time: row.expire_time,
            refund_time: row.refund_time,
            active: row.active(),
            environment: row.environment,
            provider_response: row.raw_response.clone(),
            provider_notification: row.raw_notification.clone(),
        })
    }

    /// The oracle's `ListSubscriptions`: newest-first pages with opaque
    /// cursors over (purchase_time, user_id, original_transaction_id),
    /// `after`/`before` as inclusive unix-second bounds, store filter,
    /// default limit 100 (paging-boundary divergence in the module header).
    pub fn list_subscriptions(
        &self,
        user: Option<&str>,
        limit: Option<usize>,
        cursor: Option<&str>,
        after: Option<i64>,
        before: Option<i64>,
        store_filter: Option<i32>,
    ) -> Result<SubscriptionList, SubscriptionError> {
        let store_str = store_filter.map(|s| s.to_string()).unwrap_or_default();
        let cur: Option<SubscriptionsCursor> = match cursor {
            None => None,
            Some(c) => {
                let raw = b64url_decode(c).ok_or(SubscriptionError::InvalidCursor)?;
                let parsed: SubscriptionsCursor =
                    serde_json::from_slice(&raw).map_err(|_| SubscriptionError::InvalidCursor)?;
                if let Some(u) = user {
                    if !u.is_empty() && u != parsed.user_id {
                        return Err(SubscriptionError::InvalidCursor);
                    }
                }
                if parsed.after != after.unwrap_or(0) || parsed.before != before.unwrap_or(0) {
                    return Err(SubscriptionError::InvalidCursor);
                }
                if parsed.store != store_str {
                    return Err(SubscriptionError::InvalidCursor);
                }
                Some(parsed)
            }
        };

        let st = self.state.lock().unwrap();
        let mut all: Vec<&StoredSubscription> = st
            .by_otid
            .values()
            .filter(|row| user.is_none_or(|u| u.is_empty() || row.user_id == u))
            .filter(|row| after.is_none_or(|a| row.purchase_time >= a))
            .filter(|row| before.is_none_or(|b| row.purchase_time <= b))
            .filter(|row| store_filter.is_none_or(|s| row.store == s))
            .collect();
        // Newest first: (purchase_time, user_id, original_transaction_id)
        // descending.
        all.sort_by(|a, b| {
            b.purchase_time
                .cmp(&a.purchase_time)
                .then_with(|| b.user_id.cmp(&a.user_id))
                .then_with(|| b.original_transaction_id.cmp(&a.original_transaction_id))
        });
        // The window this pass sees, kept newest-first: everything for a
        // first page, strictly older than an `is_next` cursor, strictly
        // newer than an `is_prev` cursor.
        let mut window: Vec<&StoredSubscription> = match &cur {
            None => all.to_vec(),
            Some(c) if c.is_next => all
                .iter()
                .copied()
                .filter(|row| {
                    (row.purchase_time, row.user_id.as_str(), row.original_transaction_id.as_str())
                        < (
                            c.purchase_time,
                            c.user_id.as_str(),
                            c.original_transaction_id.as_str(),
                        )
                })
                .collect(),
            Some(c) => all
                .iter()
                .copied()
                .filter(|row| {
                    (row.purchase_time, row.user_id.as_str(), row.original_transaction_id.as_str())
                        > (
                            c.purchase_time,
                            c.user_id.as_str(),
                            c.original_transaction_id.as_str(),
                        )
                })
                .collect(),
        };
        let take = limit.unwrap_or(100);
        // The row at `take` (if any) is the next page's cursor source — the
        // oracle's overflow row; it is not part of this page.
        let overflow_row = window.get(take).copied();
        window.truncate(take);

        let subscriptions: Vec<ValidatedSubscription> = window
            .iter()
            .map(|row| ValidatedSubscription {
                user_id: row.user_id.clone(),
                product_id: row.product_id.clone(),
                original_transaction_id: row.original_transaction_id.clone(),
                store: row.store,
                provider: self.registry.get_name(row.store).unwrap_or_default(),
                purchase_time: row.purchase_time,
                create_time: Some(row.create_time),
                update_time: Some(row.update_time),
                expire_time: row.expire_time,
                refund_time: row.refund_time,
                active: row.active(),
                environment: row.environment,
                provider_response: row.raw_response.clone(),
                provider_notification: row.raw_notification.clone(),
            })
            .collect();
        let next = overflow_row.map(|row| {
            encode_cursor(&SubscriptionsCursor {
                original_transaction_id: row.original_transaction_id.clone(),
                purchase_time: row.purchase_time,
                user_id: row.user_id.clone(),
                is_next: true,
                after: after.unwrap_or(0),
                before: before.unwrap_or(0),
                store: store_str.clone(),
            })
        });
        // Boundaries, one uniform rule each direction (the wallet's).
        let prev = window.first().and_then(|newest| {
            all.iter()
                .any(|row| {
                    (row.purchase_time, row.user_id.as_str(), row.original_transaction_id.as_str())
                        > (
                            newest.purchase_time,
                            newest.user_id.as_str(),
                            newest.original_transaction_id.as_str(),
                        )
                })
                .then(|| {
                    encode_cursor(&SubscriptionsCursor {
                        original_transaction_id: newest.original_transaction_id.clone(),
                        purchase_time: newest.purchase_time,
                        user_id: newest.user_id.clone(),
                        is_next: false,
                        after: after.unwrap_or(0),
                        before: before.unwrap_or(0),
                        store: store_str.clone(),
                    })
                })
        });
        Ok(SubscriptionList {
            subscriptions,
            next_cursor: next,
            prev_cursor: prev,
        })
    }
}

impl Default for SubscriptionStore {
    fn default() -> Self {
        Self::new()
    }
}

fn encode_cursor(c: &SubscriptionsCursor) -> String {
    b64url_encode(&serde_json::to_vec(c).expect("cursor serializes"))
}

// --- The oracle's `runtime.NotificationType` (IAP notification hooks) ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum NotificationType {
    /// The oracle's zero value: the subscription is stored without
    /// invoking the hook.
    #[default]
    Unknown = 0,
    Subscribed = 1,
    Renewed = 2,
    Expired = 3,
    Cancelled = 4,
    Refunded = 5,
    InGracePeriod = 6,
    OnHold = 7,
}

impl NotificationType {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

impl std::fmt::Display for NotificationType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            NotificationType::Subscribed => "SUBSCRIBED",
            NotificationType::Renewed => "RENEWED",
            NotificationType::Expired => "EXPIRED",
            NotificationType::Cancelled => "CANCELLED",
            NotificationType::Refunded => "REFUNDED",
            NotificationType::InGracePeriod => "IN_GRACE_PERIOD",
            NotificationType::OnHold => "ON_HOLD",
            NotificationType::Unknown => "UNKNOWN",
        };
        f.write_str(name)
    }
}

/// The oracle's `runtime.GoogleSubscriptionNotificationType` codes.
pub const GOOGLE_SUB_RECOVERED: i32 = 1;
pub const GOOGLE_SUB_RENEWED: i32 = 2;
pub const GOOGLE_SUB_CANCELED: i32 = 3;
pub const GOOGLE_SUB_PURCHASED: i32 = 4;
pub const GOOGLE_SUB_ON_HOLD: i32 = 5;
pub const GOOGLE_SUB_IN_GRACE_PERIOD: i32 = 6;
pub const GOOGLE_SUB_RESTARTED: i32 = 7;
pub const GOOGLE_SUB_PRICE_CHANGE_CONFIRMED: i32 = 8;
pub const GOOGLE_SUB_DEFERRED: i32 = 9;
pub const GOOGLE_SUB_PAUSED: i32 = 10;
pub const GOOGLE_SUB_PAUSE_SCHEDULE_CHANGED: i32 = 11;
pub const GOOGLE_SUB_REVOKED: i32 = 12;
pub const GOOGLE_SUB_EXPIRED: i32 = 13;
pub const GOOGLE_SUB_PRICE_CHANGE_UPDATED: i32 = 19;
pub const GOOGLE_SUB_PENDING_PURCHASE_CANCELED: i32 = 20;

/// The oracle's `appleSubscriptionNotificationType`: maps an App Store
/// notification type and subtype to the hook type; `Unknown` means stored
/// without invoking the hook.
pub fn apple_subscription_notification_type(
    notification_type: &str,
    subtype: &str,
) -> NotificationType {
    match notification_type.to_uppercase().as_str() {
        "SUBSCRIBED" => NotificationType::Subscribed,
        "DID_RENEW" | "RENEWAL_EXTENDED" => NotificationType::Renewed,
        "DID_CHANGE_RENEWAL_PREF" | "OFFER_REDEEMED" => match subtype {
            // Upgrades take effect immediately.
            "INITIAL_BUY" | "RESUBSCRIBE" | "UPGRADE" => NotificationType::Subscribed,
            // DOWNGRADE, or no subtype for a reverted downgrade or an offer
            // applied to an active subscription, take effect at the next
            // renewal.
            _ => NotificationType::Unknown,
        },
        "DID_CHANGE_RENEWAL_STATUS" => {
            if subtype == "AUTO_RENEW_DISABLED" {
                NotificationType::Cancelled
            } else {
                // AUTO_RENEW_ENABLED does not change the entitlement.
                NotificationType::Unknown
            }
        }
        "DID_FAIL_TO_RENEW" => {
            if subtype == "GRACE_PERIOD" {
                NotificationType::InGracePeriod
            } else {
                // No grace period: the App Store retries billing while
                // access is suspended.
                NotificationType::OnHold
            }
        }
        "GRACE_PERIOD_EXPIRED" => NotificationType::OnHold,
        "EXPIRED" | "REVOKE" => NotificationType::Expired,
        _ => NotificationType::Unknown,
    }
}

/// The oracle's `googleSubscriptionNotificationType`: maps a Google Play
/// subscription notification type to the hook type; `Unknown` means stored
/// without invoking the hook.
pub fn google_subscription_notification_type(google_type: i32) -> NotificationType {
    match google_type {
        GOOGLE_SUB_PURCHASED => NotificationType::Subscribed,
        GOOGLE_SUB_RENEWED | GOOGLE_SUB_RECOVERED => NotificationType::Renewed,
        // The renewal date was extended by the developer.
        GOOGLE_SUB_DEFERRED => NotificationType::Renewed,
        GOOGLE_SUB_CANCELED => NotificationType::Cancelled,
        GOOGLE_SUB_EXPIRED => NotificationType::Expired,
        GOOGLE_SUB_IN_GRACE_PERIOD => NotificationType::InGracePeriod,
        GOOGLE_SUB_ON_HOLD | GOOGLE_SUB_PAUSED => NotificationType::OnHold,
        // RESTARTED re-enables auto-renewal with no entitlement change;
        // REVOKED is refunded (and a voided-purchase notification invokes
        // the Refunded hook); the pause-schedule and price-change types do
        // not change entitlement or expiry.
        GOOGLE_SUB_RESTARTED
        | GOOGLE_SUB_REVOKED
        | GOOGLE_SUB_PAUSE_SCHEDULE_CHANGED
        | GOOGLE_SUB_PRICE_CHANGE_CONFIRMED
        | GOOGLE_SUB_PRICE_CHANGE_UPDATED => NotificationType::Unknown,
        _ => NotificationType::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purchase::STORE_GOOGLE;

    fn sub(otid: &str) -> SubscriptionUpsert {
        SubscriptionUpsert {
            user_id: "user-1".to_string(),
            store: STORE_GOOGLE,
            original_transaction_id: otid.to_string(),
            product_id: "gems_100".to_string(),
            purchase_time: 1700000000,
            environment: 1,
            expire_time: now_secs() + 7200,
            refund_time: 0,
            raw_response: String::new(),
            raw_notification: String::new(),
        }
    }

    fn payload(subs: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "subscriptions": subs })
    }

    #[test]
    fn validate_persists_and_reports_stored_state() {
        let s = SubscriptionStore::new();
        s.register_provider("custom", 1001).unwrap();
        let v = s.validate_subscription("custom", "user-1", &payload(serde_json::json!([
            {"original_transaction_id": "otid-1", "product_id": "gems_100", "purchase_time": 1700000000, "environment": 1, "expire_time": now_secs() + 7200},
        ])), true).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].original_transaction_id, "otid-1");
        assert_eq!(v[0].provider, "custom");
        assert_eq!(v[0].store, 1001);
        assert!(v[0].active);
        assert!(v[0].create_time.is_some() && v[0].update_time.is_some());
        assert_eq!(v[0].provider_notification, "{}");
        // Renewal of the same original transaction ID: stored user wins,
        // update time moves.
        let first = s
            .get_subscription_by_original_transaction_id("otid-1")
            .unwrap();
        let v2 = s.validate_subscription("custom", "user-2", &payload(serde_json::json!([
            {"original_transaction_id": "otid-1", "product_id": "gems_500", "purchase_time": 1700000000, "environment": 1, "expire_time": now_secs() + 86400},
        ])), true).unwrap();
        assert_eq!(v2[0].product_id, "gems_500");
        assert_eq!(v2[0].user_id, "user-1");
        assert!(v2[0].update_time.unwrap() > first.update_time.unwrap());
        assert_eq!(v2[0].create_time, first.create_time);
    }

    #[test]
    fn last_entry_wins_in_first_appearance_order() {
        let s = SubscriptionStore::new();
        s.register_provider("myiap", 5001).unwrap();
        let v = s.validate_subscription("myiap", "user-1", &payload(serde_json::json!([
            {"original_transaction_id": "a", "product_id": "x", "purchase_time": 1700000000, "environment": 2, "expire_time": now_secs() + 7200},
            {"original_transaction_id": "b", "product_id": "y", "purchase_time": 1700000001, "environment": 2, "expire_time": now_secs() + 7200},
            {"original_transaction_id": "a", "product_id": "z", "purchase_time": 1700000002, "environment": 2, "expire_time": now_secs() + 7200},
        ])), true).unwrap();
        // Response order: first appearance; content: the last entry.
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].original_transaction_id, "a");
        assert_eq!(v[0].product_id, "z");
        assert_eq!(v[1].original_transaction_id, "b");
        let row = s.get_subscription_by_original_transaction_id("a").unwrap();
        assert_eq!(row.product_id, "z");
    }

    #[test]
    fn invalid_receipts_rejected() {
        let s = SubscriptionStore::new();
        assert!(matches!(
            s.validate_subscription("ghost", "user-1", &payload(serde_json::json!([])), true)
                .unwrap_err(),
            SubscriptionError::ProviderNotFound(_)
        ));
        s.register_provider("myiap", 5001).unwrap();
        assert!(matches!(
            s.validate_subscription("myiap", "user-1", &payload(serde_json::json!([])), true)
                .unwrap_err(),
            SubscriptionError::NoSubscriptions
        ));
        assert!(matches!(
            s.validate_subscription("myiap", "user-1", &payload(serde_json::json!([
                {"product_id": "x", "expire_time": 1},
            ])), true).unwrap_err(),
            SubscriptionError::MissingOriginalTransactionId
        ));
        // Nothing stored from rejected batches.
        assert!(s
            .get_subscription_by_original_transaction_id("a")
            .is_none());
    }

    #[test]
    fn other_store_conflict_is_not_stored() {
        let s = SubscriptionStore::new();
        let mut row = sub("otid-1");
        row.store = STORE_GOOGLE;
        s.record_subscription(row).unwrap();
        s.register_provider("myiap", 5001).unwrap();
        let v = s.validate_subscription("myiap", "user-1", &payload(serde_json::json!([
            {"original_transaction_id": "otid-1", "product_id": "hijack", "purchase_time": 1700000000, "environment": 1, "expire_time": now_secs() + 7200},
        ])), true).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].create_time.is_none());
        assert!(v[0].update_time.is_none());
        assert!(v[0].provider_notification.is_empty());
        let stored = s.get_subscription_by_original_transaction_id("otid-1").unwrap();
        assert_eq!(stored.store, STORE_GOOGLE);
        assert_eq!(stored.product_id, "gems_100");
    }

    #[test]
    fn apple_refund_of_earlier_period_keeps_newer_period() {
        let s = SubscriptionStore::new();
        let mut first = sub("otid-1");
        first.store = STORE_APPLE;
        first.product_id = "P1".to_string();
        first.expire_time = now_secs() + 7200;
        s.record_subscription(first).unwrap();
        // Refund of an earlier transaction: newer period was paid for.
        let mut earlier = sub("otid-1");
        earlier.store = STORE_APPLE;
        earlier.product_id = "P2".to_string();
        earlier.expire_time = now_secs() - 86400;
        earlier.refund_time = 1700003600;
        let row = s.record_subscription(earlier).unwrap();
        assert_eq!(row.product_id, "P1");
        assert_eq!(row.expire_time, now_secs() + 7200);
        assert_eq!(row.refund_time, 0);
    }

    #[test]
    fn refund_case_keeps_stored_refund_without_newer_period() {
        let s = SubscriptionStore::new();
        let mut base = sub("otid-1");
        base.refund_time = 1700003600;
        base.expire_time = now_secs() + 7200;
        let row = s.record_subscription(base).unwrap();
        assert_eq!(row.refund_time, 1700003600);
        // Empty refund, not a newer period: stored refund applies.
        let mut again = sub("otid-1");
        again.expire_time = now_secs() + 3600;
        let row = s.record_subscription(again).unwrap();
        assert_eq!(row.refund_time, 1700003600);
        // Empty refund but a newer period: the exclusion wins.
        let mut newer = sub("otid-1");
        newer.expire_time = now_secs() + 86400;
        let row = s.record_subscription(newer).unwrap();
        assert_eq!(row.refund_time, 0);
        // A real refund against an earlier period replaces it.
        let mut refunded = sub("otid-1");
        refunded.refund_time = 1700009999;
        refunded.expire_time = now_secs() + 100;
        let row = s.record_subscription(refunded).unwrap();
        assert_eq!(row.refund_time, 1700009999);
    }

    #[test]
    fn update_keeps_stored_user_purchase_time_and_environment() {
        let s = SubscriptionStore::new();
        let mut first = sub("otid-1");
        first.environment = 2;
        s.record_subscription(first).unwrap();
        let mut again = sub("otid-1");
        again.user_id = "user-2".to_string();
        again.purchase_time = 1799999999;
        again.environment = 1;
        let row = s.record_subscription(again).unwrap();
        assert_eq!(row.user_id, "user-1");
        assert_eq!(row.purchase_time, 1700000000);
        assert_eq!(row.environment, 2);
        assert!(row.update_time > row.create_time);
    }

    #[test]
    fn raw_response_defaults_and_kept_on_update() {
        let s = SubscriptionStore::new();
        let row = s.record_subscription(sub("otid-1")).unwrap();
        assert_eq!(row.raw_response, "{}");
        assert_eq!(row.raw_notification, "{}");
        let again = sub("otid-1");
        let row = s.record_subscription(again).unwrap();
        assert_eq!(row.raw_response, "{}");
        let mut set = sub("otid-1");
        set.raw_response = r#"{"jws":"x"}"#.to_string();
        set.raw_notification = r#"{"n":1}"#.to_string();
        let row = s.record_subscription(set).unwrap();
        assert_eq!(row.raw_response, r#"{"jws":"x"}"#);
        assert_eq!(row.raw_notification, r#"{"n":1}"#);
    }

    #[test]
    fn getters_active_quirks() {
        let s = SubscriptionStore::new();
        let mut row = sub("otid-1");
        row.product_id = "gems_100".to_string();
        row.refund_time = 1700003600;
        row.expire_time = now_secs() + 7200;
        s.record_subscription(row).unwrap();
        // GetSubscriptionByProductId quirk: active ignores the refund.
        let by_product = s.get_subscription_by_product_id("user-1", "gems_100").unwrap();
        assert!(by_product.active);
        // By-transaction-id: refund ends access.
        let by_otid = s.get_subscription_by_original_transaction_id("otid-1").unwrap();
        assert!(!by_otid.active);
        // Not found.
        assert!(matches!(
            s.get_subscription_by_product_id("user-1", "nope").unwrap_err(),
            SubscriptionError::NotFound
        ));
        assert!(s.get_subscription_by_original_transaction_id("nope").is_none());
    }

    #[test]
    fn list_pages_with_cursors_and_filters() {
        let s = SubscriptionStore::new();
        for i in 0..5 {
            let mut row = sub(&format!("otid-{i}"));
            row.purchase_time = 1700000000 + i;
            row.expire_time = now_secs() + 7200;
            s.record_subscription(row).unwrap();
        }
        let p1 = s.list_subscriptions(None, Some(2), None, None, None, None).unwrap();
        assert_eq!(p1.subscriptions.len(), 2);
        assert_eq!(p1.subscriptions[0].purchase_time, 1700000004);
        assert!(p1.next_cursor.is_some());
        let p2 = s
            .list_subscriptions(None, Some(2), p1.next_cursor.as_deref(), None, None, None)
            .unwrap();
        // The next cursor points at p1's overflow row, so p2 starts strictly
        // below it.
        assert_eq!(p2.subscriptions[0].purchase_time, 1700000001);
        assert!(p2.prev_cursor.is_some());
        let back = s
            .list_subscriptions(None, Some(2), p2.prev_cursor.as_deref(), None, None, None)
            .unwrap();
        assert_eq!(back.subscriptions[0].purchase_time, 1700000004);
        // after/before bounds are inclusive, as the oracle's SQL.
        let bounded = s
            .list_subscriptions(None, None, None, Some(1700000001), Some(1700000002), None)
            .unwrap();
        assert_eq!(bounded.subscriptions.len(), 2);
        // Store filter.
        let filtered = s
            .list_subscriptions(None, None, None, None, None, Some(STORE_GOOGLE))
            .unwrap();
        assert_eq!(filtered.subscriptions.len(), 5);
        // A changed filter invalidates the cursor.
        assert!(matches!(
            s.list_subscriptions(None, Some(2), p1.next_cursor.as_deref(), Some(9), None, None)
                .unwrap_err(),
            SubscriptionError::InvalidCursor
        ));
        // Bad cursor bytes.
        assert!(matches!(
            s.list_subscriptions(None, None, Some("!!!"), None, None, None).unwrap_err(),
            SubscriptionError::InvalidCursor
        ));
    }

    #[test]
    fn registry_shared_between_stores() {
        let registry = Arc::new(IapRegistryHandle::new());
        let purchases = crate::purchase::PurchaseStore::with_registry(registry.clone());
        let subs = SubscriptionStore::with_registry(registry.clone());
        purchases.register_provider("shared", 7001).unwrap();
        let v = subs
            .validate_subscription("shared", "user-1", &payload(serde_json::json!([
                {"original_transaction_id": "otid-1", "product_id": "x", "purchase_time": 1, "environment": 2, "expire_time": now_secs() + 7200},
            ])), true)
            .unwrap();
        assert_eq!(v[0].store, 7001);
        assert_eq!(v[0].provider, "shared");
        let listed = subs.list_subscriptions(None, None, None, None, None, None).unwrap();
        assert_eq!(listed.subscriptions[0].provider, "shared");
    }

    #[test]
    fn apple_notification_type_mapping() {
        assert_eq!(
            apple_subscription_notification_type("SUBSCRIBED", ""),
            NotificationType::Subscribed
        );
        assert_eq!(
            apple_subscription_notification_type("DID_RENEW", "BILLING_RECOVERY"),
            NotificationType::Renewed
        );
        assert_eq!(
            apple_subscription_notification_type("did_change_renewal_pref", "UPGRADE"),
            NotificationType::Subscribed
        );
        assert_eq!(
            apple_subscription_notification_type("DID_CHANGE_RENEWAL_PREF", "DOWNGRADE"),
            NotificationType::Unknown
        );
        assert_eq!(
            apple_subscription_notification_type("DID_CHANGE_RENEWAL_STATUS", "AUTO_RENEW_DISABLED"),
            NotificationType::Cancelled
        );
        assert_eq!(
            apple_subscription_notification_type("DID_CHANGE_RENEWAL_STATUS", "AUTO_RENEW_ENABLED"),
            NotificationType::Unknown
        );
        assert_eq!(
            apple_subscription_notification_type("DID_FAIL_TO_RENEW", "GRACE_PERIOD"),
            NotificationType::InGracePeriod
        );
        assert_eq!(
            apple_subscription_notification_type("DID_FAIL_TO_RENEW", "BILLING_RETRY"),
            NotificationType::OnHold
        );
        assert_eq!(
            apple_subscription_notification_type("GRACE_PERIOD_EXPIRED", ""),
            NotificationType::OnHold
        );
        assert_eq!(
            apple_subscription_notification_type("EXPIRED", "VOLUNTARY"),
            NotificationType::Expired
        );
        assert_eq!(
            apple_subscription_notification_type("REVOKE", ""),
            NotificationType::Expired
        );
        assert_eq!(
            apple_subscription_notification_type("REFUND", ""),
            NotificationType::Unknown
        );
    }

    #[test]
    fn google_notification_type_mapping() {
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_PURCHASED),
            NotificationType::Subscribed
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_RENEWED),
            NotificationType::Renewed
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_RECOVERED),
            NotificationType::Renewed
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_DEFERRED),
            NotificationType::Renewed
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_CANCELED),
            NotificationType::Cancelled
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_EXPIRED),
            NotificationType::Expired
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_IN_GRACE_PERIOD),
            NotificationType::InGracePeriod
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_ON_HOLD),
            NotificationType::OnHold
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_PAUSED),
            NotificationType::OnHold
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_REVOKED),
            NotificationType::Unknown
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_RESTARTED),
            NotificationType::Unknown
        );
        assert_eq!(
            google_subscription_notification_type(GOOGLE_SUB_PENDING_PURCHASE_CANCELED),
            NotificationType::Unknown
        );
    }
}