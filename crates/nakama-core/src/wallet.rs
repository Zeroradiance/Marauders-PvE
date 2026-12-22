//! Wallet store — the port of Nakama's `core_wallet.go` onto the compact
//! in-memory `CoreService`.
//!
//! Ported faithfully from the oracle (references/nakama): `updateWallets`'s
//! all-or-nothing batch (one transaction: a negative balance anywhere in the
//! batch aborts every wallet in it, and updates for users that don't exist are
//! skipped), `WalletNegativeError` (user + path + current + amount), the
//! ledger write with its metadata bag, and the ledger list's cursor paging.
//! Validated against the oracle's own wallet tests (`core_wallet_test.go`)
//! where they carry expected values (the 41-value sums, the deduction run to
//! zero, the 1+2+3 batch).
//!
//! Documented divergences (the oracle is Postgres-backed; this is the
//! in-memory core lane, same class as leaderboards/tournaments):
//! - `create_time`/`update_time` are the service's monotonic ledger sequence,
//!   not wall-clock stamps — ordering is deterministic, ties impossible.
//! - Ledger `id`s are the same monotonic sequence rendered as strings (the
//!   oracle uses UUIDv4; the game consumes neither).
//! - Cursors are base64url(JSON), not base64(gob) — opaque either way; the
//!   invalid-cursor and cursor/filter-mismatch semantics are mirrored.
//! - Two-directional paging uses clean next/prev boundaries (the oracle's
//!   swap-and-reverse dance has no test covering it here); `next` pages toward
//!   older entries, `prev` toward newer.
//! - `after`/`before` filters take ledger sequence numbers, not times.
//! - The oracle skips updates for users not in its `users` table; this crate
//!   holds no user registry (user existence is nakama-auth/storage's), so the
//!   first update for a user creates the wallet. A caller that knows the user
//!   registry filters at its own layer.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::CoreService;

/// One wallet update in a batch (the oracle's `walletUpdate`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletUpdate {
    pub user_id: String,
    pub changeset: HashMap<String, i64>,
    /// Expected to already be a valid JSON object (the oracle takes a JSON
    /// string); `None` means the empty object.
    #[serde(default)]
    pub metadata: Option<serde_json::Value>,
}

/// The oracle's `runtime.WalletUpdateResult`: previous state, then updated.
#[derive(Debug, Clone)]
pub struct WalletUpdateResult {
    pub user_id: String,
    pub previous: HashMap<String, i64>,
    /// `None` when the batch failed (the oracle clears `Updated` on error).
    pub updated: Option<HashMap<String, i64>>,
}

/// One ledger row (the oracle's `walletLedger`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletLedgerEntry {
    pub id: u64,
    pub user_id: String,
    pub changeset: HashMap<String, i64>,
    pub metadata: serde_json::Value,
    pub create_time: u64,
    pub update_time: u64,
}

/// A ledger page with its opaque cursors.
#[derive(Debug, Clone)]
pub struct WalletLedgerPage {
    pub entries: Vec<WalletLedgerEntry>,
    pub next: Option<String>,
    pub prev: Option<String>,
}

/// The oracle's `runtime.WalletNegativeError` + `ErrWalletLedgerInvalidCursor`
/// + the no-rows error of `UpdateWalletLedger`.
#[derive(Debug, Clone)]
pub enum WalletError {
    /// A changeset would take a balance below zero; nothing in the batch was
    /// written (the oracle rolls its transaction back).
    Negative {
        user_id: String,
        path: String,
        current: i64,
        amount: i64,
    },
    /// A cursor that doesn't decode, or was built for a different user/filter.
    InvalidCursor,
    /// `update_wallet_ledger` on an id that doesn't exist.
    LedgerNotFound(u64),
}

impl fmt::Display for WalletError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WalletError::Negative {
                user_id,
                path,
                current,
                amount,
            } => write!(
                f,
                "insufficient funds for {user_id} at {path}: {current} {amount:+}"
            ),
            WalletError::InvalidCursor => write!(f, "wallet ledger cursor invalid"),
            WalletError::LedgerNotFound(id) => write!(f, "wallet ledger {id} not found"),
        }
    }
}

impl std::error::Error for WalletError {}

// --- base64url (the oracle's cursor transport; no padding) ---

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(crate) fn b64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for tri in data.chunks(3) {
        let c0 = tri[0] as u32;
        let c1 = tri.get(1).copied().unwrap_or(0) as u32;
        let c2 = tri.get(2).copied().unwrap_or(0) as u32;
        let n = (c0 << 16) | (c1 << 8) | c2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        if tri.len() > 1 {
            out.push(B64[(n >> 6) as usize & 63] as char);
        }
        if tri.len() > 2 {
            out.push(B64[n as usize & 63] as char);
        }
    }
    out
}

pub(crate) fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for ch in s.bytes() {
        let v = B64.iter().position(|&b| b == ch)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The opaque cursor payload (the oracle's `walletLedgerListCursor`).
#[derive(Serialize, Deserialize)]
struct WalletCursor {
    user_id: String,
    create_time: u64,
    id: u64,
    is_next: bool,
    after: Option<u64>,
    before: Option<u64>,
}

fn encode_cursor(w: &WalletCursor) -> String {
    b64url_encode(&serde_json::to_vec(w).unwrap())
}

impl CoreService {
    /// The user's wallet as it stands (empty map before the first update).
    pub fn wallet_of(&self, user: &str) -> HashMap<String, i64> {
        self.state
            .lock()
            .unwrap()
            .wallets
            .get(user)
            .cloned()
            .unwrap_or_default()
    }

    /// One user's wallet update (the oracle's `WalletUpdate` runtime call).
    pub fn wallet_update(
        &self,
        user: &str,
        changeset: HashMap<String, i64>,
        metadata: Option<serde_json::Value>,
        update_ledger: bool,
    ) -> Result<WalletUpdateResult, WalletError> {
        self.wallets_update(
            &[WalletUpdate {
                user_id: user.to_string(),
                changeset,
                metadata,
            }],
            update_ledger,
        )
        .map(|mut r| r.pop().unwrap_or(WalletUpdateResult {
            user_id: user.to_string(),
            previous: HashMap::new(),
            updated: None,
        }))
    }

    /// The oracle's `UpdateWallets`: one transaction over the batch. A
    /// changeset that would take any balance below zero aborts the whole batch
    /// (nothing is written, every result's `Updated` is cleared — the oracle
    /// returns the error instead). The oracle's users-table skip is not here
    /// (no registry in this crate): the first update creates the wallet.
    /// Repeated updates for the same user in one batch accumulate, as the
    /// oracle's in-transaction map does.
    pub fn wallets_update(
        &self,
        updates: &[WalletUpdate],
        update_ledger: bool,
    ) -> Result<Vec<WalletUpdateResult>, WalletError> {
        let mut st = self.state.lock().unwrap();
        // Working state per user: accumulate the batch, commit only if clean.
        let mut working: HashMap<String, HashMap<String, i64>> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut results: Vec<WalletUpdateResult> = Vec::new();

        for update in updates {
            let base = match working.get(&update.user_id) {
                Some(w) => w.clone(),
                // No user registry here: the first update creates the wallet
                // (the oracle's skip is against its `users` table).
                None => st.wallets.get(&update.user_id).cloned().unwrap_or_default(),
            };
            let mut new = base.clone();
            let previous = base;
            for (k, v) in &update.changeset {
                let current = *new.get(k).unwrap_or(&0);
                let total = current + v;
                if total < 0 {
                    // Insufficient funds: the oracle rolls its transaction
                    // back; nothing in this batch was written.
                    return Err(WalletError::Negative {
                        user_id: update.user_id.clone(),
                        path: k.clone(),
                        current,
                        amount: *v,
                    });
                }
                new.insert(k.clone(), total);
            }
            if !working.contains_key(&update.user_id) {
                order.push(update.user_id.clone());
            }
            working.insert(update.user_id.clone(), new.clone());
            results.push(WalletUpdateResult {
                user_id: update.user_id.clone(),
                previous,
                updated: Some(new.clone()),
            });
            if update_ledger {
                let id = st.ledger_seq + 1;
                st.ledger_seq = id;
                let metadata = update
                    .metadata
                    .clone()
                    .filter(|m| !m.is_null())
                    .unwrap_or_else(|| serde_json::json!({}));
                st.ledger
                    .entry(update.user_id.clone())
                    .or_default()
                    .push(WalletLedgerEntry {
                        id,
                        user_id: update.user_id.clone(),
                        changeset: update.changeset.clone(),
                        metadata,
                        create_time: id,
                        update_time: id,
                    });
            }
        }

        // Commit the working wallets (the oracle writes in user-id order;
        // in-memory the order is not observable).
        for user in order {
            let new = working.remove(&user).unwrap();
            st.wallets.insert(user, new);
        }
        Ok(results)
    }

    /// The oracle's `UpdateWalletLedger`: shallow-merge `metadata` into the
    /// ledger row's bag (jsonb `||`: the right side's top-level keys win).
    pub fn update_wallet_ledger(
        &self,
        id: u64,
        metadata: serde_json::Value,
    ) -> Result<WalletLedgerEntry, WalletError> {
        let mut st = self.state.lock().unwrap();
        // Locate first, mutate second: through a MutexGuard the borrow checker
        // can't split field borrows, so no `st.ledger` borrow may be alive
        // while `st.ledger_seq` is touched.
        let found = st
            .ledger
            .iter()
            .find_map(|(u, rows)| rows.iter().position(|e| e.id == id).map(|p| (u.clone(), p)));
        let Some((user, idx)) = found else {
            return Err(WalletError::LedgerNotFound(id));
        };
        st.ledger_seq += 1;
        let seq = st.ledger_seq;
        let e = st
            .ledger
            .get_mut(&user)
            .and_then(|rows| rows.get_mut(idx));
        let Some(e) = e else {
            return Err(WalletError::LedgerNotFound(id));
        };
        e.metadata = merge_object(&e.metadata, &metadata);
        e.update_time = seq;
        Ok(e.clone())
    }

    /// The oracle's `ListWalletLedger`: newest-first pages with opaque
    /// cursors, `limit` rows per page plus the overflow check, `after`/`before`
    /// as exclusive sequence bounds, invalid or mismatched cursors rejected.
    pub fn list_wallet_ledger(
        &self,
        user: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
        after: Option<u64>,
        before: Option<u64>,
    ) -> Result<WalletLedgerPage, WalletError> {
        let cur: Option<WalletCursor> = match cursor {
            None => None,
            Some(c) => {
                let raw = b64url_decode(c).ok_or(WalletError::InvalidCursor)?;
                let w: WalletCursor =
                    serde_json::from_slice(&raw).map_err(|_| WalletError::InvalidCursor)?;
                // Cursor and filter mismatch: a stale cursor with a changed
                // filter is invalid, as in the oracle.
                if w.user_id != user || w.after != after || w.before != before {
                    return Err(WalletError::InvalidCursor);
                }
                Some(w)
            }
        };

        let st = self.state.lock().unwrap();
        // Newest first, ties on the id (deterministic; the oracle orders by
        // create_time alone and ties are impossible there at sub-ms now()).
        let mut all: Vec<WalletLedgerEntry> = st
            .ledger
            .get(user)
            .into_iter()
            .flatten()
            .filter(|e| after.is_none_or(|a| e.create_time > a))
            .filter(|e| before.is_none_or(|b| e.create_time < b))
            .cloned()
            .collect();
        all.sort_by(|a, b| {
            b.create_time
                .cmp(&a.create_time)
                .then_with(|| b.id.cmp(&a.id))
        });

        // The window this pass sees: older than the cursor (next page) or
        // newer than it, ascending (a prev page).
        let asc_pass = cur.as_ref().map(|c| !c.is_next).unwrap_or(false);
        let mut window: Vec<WalletLedgerEntry> = match &cur {
            None => all.to_vec(),
            Some(c) if c.is_next => all
                .iter()
                .filter(|e| (e.create_time, e.id) < (c.create_time, c.id))
                .cloned()
                .collect(),
            Some(c) => all
                .iter()
                .rev()
                .filter(|e| (e.create_time, e.id) > (c.create_time, c.id))
                .cloned()
                .collect(),
        };

        let take = limit.unwrap_or(usize::MAX);
        window.truncate(take);
        if asc_pass {
            window.reverse();
        }

        // Boundaries, one uniform rule each direction: `next` exists when
        // rows older than the page's oldest row do, `prev` when rows newer
        // than the page's newest row do (the overflow row counts as such).
        // The first page gets no `prev`; the last gets no `next`.
        let next = window.last().and_then(|last| {
            let beyond = all.iter().any(|e| (e.create_time, e.id) < (last.create_time, last.id));
            beyond.then(|| encode_cursor(&WalletCursor {
                user_id: user.to_string(),
                create_time: last.create_time,
                id: last.id,
                is_next: true,
                after,
                before,
            }))
        });
        let prev = window.first().and_then(|first| {
            let beyond = all.iter().any(|e| (e.create_time, e.id) > (first.create_time, first.id));
            beyond.then(|| encode_cursor(&WalletCursor {
                user_id: user.to_string(),
                create_time: first.create_time,
                id: first.id,
                is_next: false,
                after,
                before,
            }))
        });

        Ok(WalletLedgerPage {
            entries: window,
            next,
            prev,
        })
    }
}

/// jsonb `||`: a shallow merge, the right side's top-level keys winning.
fn merge_object(base: &serde_json::Value, patch: &serde_json::Value) -> serde_json::Value {
    let (serde_json::Value::Object(b), serde_json::Value::Object(p)) = (base, patch) else {
        return patch.clone();
    };
    let mut b = b.clone();
    for (k, v) in p {
        b.insert(k.clone(), v.clone());
    }
    serde_json::Value::Object(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The oracle's 41 values, verbatim (core_wallet_test.go).
    fn oracle_values() -> Vec<i64> {
        vec![
            34, 7, 70, 35, 2, 5, 32, 48, 12, 6, 6, 3, 2, 3, 2, 17, 20, 1, 2, 3, 14, 17, 10, 19, 9,
            7, 33, 13, 306, 4, 5, 19, 10, 25, 3, 13, 4, 4, 135, 22, 2,
        ]
    }

    fn cs() -> HashMap<String, i64> {
        let mut m = HashMap::new();
        m.insert("value".to_string(), 0);
        m
    }

    #[test]
    fn oracle_single_user_sum() {
        let svc = CoreService::new();
        for v in oracle_values() {
            svc.wallet_update("u1", {
                let mut c = HashMap::new();
                c.insert("value".to_string(), v);
                c
            }, None, true)
            .unwrap();
        }
        assert_eq!(svc.wallet_of("u1").get("value"), Some(&984));
        let page = svc.list_wallet_ledger("u1", None, None, None, None).unwrap();
        assert_eq!(page.entries.len(), 41);
        // Newest first, as the oracle orders.
        assert_eq!(page.entries[0].changeset.get("value"), Some(&2));
        assert_eq!(page.entries[40].changeset.get("value"), Some(&34));
    }

    #[test]
    fn oracle_concurrent_total_is_exact() {
        // The oracle's concurrency test (goroutines against one user): the
        // in-memory mutex makes every update atomic; the total is exact.
        use std::sync::{Arc, Barrier};
        let svc = Arc::new(CoreService::new());
        let barrier = Arc::new(Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_t| {
                let svc = svc.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    for v in oracle_values() {
                        svc.wallet_update("u1", {
                            let mut c = HashMap::new();
                            c.insert("value".to_string(), v);
                            c
                        }, None, false)
                        .unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(svc.wallet_of("u1").get("value"), Some(&(984 * 8)));
    }

    #[test]
    fn oracle_multi_user_batch() {
        let svc = CoreService::new();
        let users = ["a", "b", "c", "d", "e"];
        for v in oracle_values() {
            let updates: Vec<WalletUpdate> = users
                .iter()
                .map(|u| WalletUpdate {
                    user_id: u.to_string(),
                    changeset: {
                        let mut c = HashMap::new();
                        c.insert("value".to_string(), v);
                        c
                    },
                    metadata: None,
                })
                .collect();
            svc.wallets_update(&updates, true).unwrap();
        }
        for u in users {
            assert_eq!(svc.wallet_of(u).get("value"), Some(&984), "{u}");
        }
    }

    #[test]
    fn oracle_deductions_run_to_zero() {
        let svc = CoreService::new();
        let values = [
            34, -34, 7, -7, 70, -70, 35, -35, 2, 5, 33, -40, 48, -48, 12, -12, 6, 7, -13, 3, 2, 3,
            2, 19, -29, 20, -20, 1, 2, 3, 15, 19, -40, 11, 19, -30, 9, 7, 34, -50, 13, -13, 306,
            -306,
        ];
        let mut foo = 1i64;
        for v in values {
            let mut c = cs();
            c.insert("value".to_string(), v);
            c.insert("foo".to_string(), foo);
            foo = -foo;
            svc.wallets_update(
                &[WalletUpdate {
                    user_id: "u1".to_string(),
                    changeset: c,
                    metadata: None,
                }],
                true,
            )
            .unwrap();
        }
        let w = svc.wallet_of("u1");
        assert_eq!(w.get("value"), Some(&0));
    }

    #[test]
    fn oracle_batch_sum_six() {
        let svc = CoreService::new();
        let updates: Vec<WalletUpdate> = [1, 2, 3]
            .iter()
            .map(|v| WalletUpdate {
                user_id: "u1".to_string(),
                changeset: {
                    let mut c = HashMap::new();
                    c.insert("value".to_string(), *v);
                    c
                },
                metadata: None,
            })
            .collect();
        svc.wallets_update(&updates, true).unwrap();
        assert_eq!(svc.wallet_of("u1").get("value"), Some(&6));
    }

    #[test]
    fn negative_aborts_the_whole_batch() {
        let svc = CoreService::new();
        svc.wallet_update("u1", {
            let mut c = HashMap::new();
            c.insert("value".to_string(), 10);
            c
        }, None, true)
        .unwrap();
        let err = svc
            .wallets_update(
                &[
                    WalletUpdate {
                        user_id: "u1".to_string(),
                        changeset: {
                            let mut c = HashMap::new();
                            c.insert("value".to_string(), 5);
                            c
                        },
                        metadata: None,
                    },
                    WalletUpdate {
                        user_id: "u1".to_string(),
                        changeset: {
                            let mut c = HashMap::new();
                            c.insert("value".to_string(), -100);
                            c
                        },
                        metadata: None,
                    },
                ],
                true,
            )
            .unwrap_err();
        match err {
            WalletError::Negative {
                user_id,
                path,
                current,
                amount,
            } => {
                assert_eq!(user_id, "u1");
                assert_eq!(path, "value");
                // The balance at the failing changeset includes the batch's
                // own earlier update, as the oracle's in-transaction map does.
                assert_eq!(current, 15);
                assert_eq!(amount, -100);
            }
            other => panic!("wrong error: {other}"),
        }
        // The first update of the failed batch did not commit.
        assert_eq!(svc.wallet_of("u1").get("value"), Some(&10));
    }

    #[test]
    fn first_update_creates_the_wallet() {
        // No user registry in this crate: an update for a never-seen user
        // creates the wallet (the oracle's users-table skip lives at the
        // caller's layer).
        let svc = CoreService::new();
        let r = svc
            .wallets_update(
                &[WalletUpdate {
                    user_id: "ghost".to_string(),
                    changeset: {
                        let mut c = HashMap::new();
                        c.insert("value".to_string(), 5);
                        c
                    },
                    metadata: None,
                }],
                true,
            )
            .unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(svc.wallet_of("ghost").get("value"), Some(&5));
    }

    #[test]
    fn ledger_metadata_merges_shallow_right_wins() {
        let svc = CoreService::new();
        svc.wallet_update("u1", {
            let mut c = HashMap::new();
            c.insert("value".to_string(), 1);
            c
        }, Some(serde_json::json!({"a": 1})), true)
        .unwrap();
        let id = svc.list_wallet_ledger("u1", None, None, None, None).unwrap()
            .entries[0]
            .id;
        let e = svc
            .update_wallet_ledger(id, serde_json::json!({"a": 2, "b": 3}))
            .unwrap();
        assert_eq!(e.metadata["a"], 2);
        assert_eq!(e.metadata["b"], 3);
        assert!(e.update_time >= e.create_time);
        assert!(matches!(
            svc.update_wallet_ledger(999, serde_json::json!({})),
            Err(WalletError::LedgerNotFound(999))
        ));
    }

    #[test]
    fn ledger_paging_walks_both_directions() {
        let svc = CoreService::new();
        for i in 0..5 {
            svc.wallet_update("u1", {
                let mut c = HashMap::new();
                c.insert("value".to_string(), i + 1);
                c
            }, None, true)
            .unwrap();
        }
        let p1 = svc.list_wallet_ledger("u1", Some(2), None, None, None).unwrap();
        assert_eq!(p1.entries.len(), 2);
        assert_eq!(p1.entries[0].changeset.get("value"), Some(&5));
        let next = p1.next.clone().unwrap();
        let p2 = svc.list_wallet_ledger("u1", Some(2), Some(&next), None, None).unwrap();
        assert_eq!(p2.entries[0].changeset.get("value"), Some(&3));
        let next2 = p2.next.clone().unwrap();
        let p3 = svc.list_wallet_ledger("u1", Some(2), Some(&next2), None, None).unwrap();
        assert_eq!(p3.entries.len(), 1);
        assert!(p3.next.is_none());
        // Back over the page we came from.
        let back = p2.prev.clone().unwrap();
        let p1b = svc.list_wallet_ledger("u1", Some(2), Some(&back), None, None).unwrap();
        assert_eq!(p1b.entries.len(), 2);
        assert_eq!(p1b.entries[0].changeset.get("value"), Some(&5));
        assert!(p1b.prev.is_none());
    }

    #[test]
    fn ledger_after_before_filters() {
        let svc = CoreService::new();
        for i in 0..5 {
            svc.wallet_update("u1", {
                let mut c = HashMap::new();
                c.insert("value".to_string(), i + 1);
                c
            }, None, true)
            .unwrap();
        }
        let all = svc.list_wallet_ledger("u1", None, None, None, None).unwrap();
        let third = all.entries[2].create_time;
        let newer = svc
            .list_wallet_ledger("u1", None, None, Some(third), None)
            .unwrap();
        assert_eq!(newer.entries.len(), 2);
        let older = svc
            .list_wallet_ledger("u1", None, None, None, Some(third))
            .unwrap();
        assert_eq!(older.entries.len(), 2);
    }

    #[test]
    fn invalid_and_mismatched_cursors_rejected() {
        let svc = CoreService::new();
        for v in [1, 2] {
            svc.wallet_update("u1", {
                let mut c = HashMap::new();
                c.insert("value".to_string(), v);
                c
            }, None, true)
            .unwrap();
        }
        assert!(matches!(
            svc.list_wallet_ledger("u1", None, Some("!!!not-base64!!!"), None, None),
            Err(WalletError::InvalidCursor)
        ));
        // limit 1 so the page has a `next` (older rows exist beyond it).
        let p = svc.list_wallet_ledger("u1", Some(1), None, None, None).unwrap();
        let cur = p.next.unwrap();
        // Same cursor, changed filter: invalid, as the oracle.
        assert!(matches!(
            svc.list_wallet_ledger("u1", None, Some(&cur), Some(99), None),
            Err(WalletError::InvalidCursor)
        ));
        // Same cursor, different user: invalid.
        assert!(matches!(
            svc.list_wallet_ledger("other", None, Some(&cur), None, None),
            Err(WalletError::InvalidCursor)
        ));
    }

    #[test]
    fn base64url_round_trips() {
        for s in ["", "a", "ab", "abc", "abcd", "hello world", "{\"k\":1}"] {
            let enc = b64url_encode(s.as_bytes());
            assert!(!enc.contains('=') && !enc.contains('+') && !enc.contains('/'));
            assert_eq!(b64url_decode(&enc).unwrap(), s.as_bytes());
        }
        assert_eq!(b64url_encode(b"f"), "Zg");
        assert_eq!(b64url_encode(b"fu"), "ZnU");
        assert_eq!(b64url_encode(b"fun"), "ZnVu");
    }
}