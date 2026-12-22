//! The leaderboard store — the port of the oracle's `core_leaderboard.go`
//! record layer (`LeaderboardRecordWrite`, `LeaderboardRecordDelete`,
//! `LeaderboardRecordsList`, `LeaderboardRecordsHaystack`,
//! `calculateExpiryOverride`) that the native `api_leaderboard.go` surface
//! sits on. The older, simpler in-memory leaderboard on `CoreService` (the one
//! the game-RPC handlers use) stays as it is; this is the oracle-faithful
//! store the native surface talks to, in the same mold as the purchase /
//! subscription / tournament stores.
//!
//! Ported faithfully:
//! - the authoritative gate (`authoritative` — the oracle's `caller !=
//!   uuid.Nil` guard always holds on the native surface),
//! - the operator semantics with the oracle's no-op filters, verbatim quirks
//!   included: zero-delta increment/decrement is a no-op, a set of identical
//!   values is a no-op, and best compares `score OR subscore` (not a tuple)
//!   against the stored row; a no-op write reads the row back unchanged
//!   (`num_score` not bumped),
//! - insert seeds `scoreAbs`/`subscoreAbs` verbatim (decrement seeds 0/0),
//!   `num_score` starts at the column default of 1 and every filter-passing
//!   update bumps it, `metadata` defaults to `{}` and coalesces (an empty
//!   update keeps the stored value),
//! - per-reset-schedule iteration: a scheduled board's records live under the
//!   next-reset expiry, and both the listings and the delete target the
//!   current iteration only,
//! - sort orders: ASC `score, subscore, owner_id` ascending; DESC the same
//!   columns descending (the oracle's `ORDER BY` tiebreak), owner-id cursor
//!   paging on the main page.
//!
//! Documented divergences from the oracle:
//! - the oracle keeps tournaments and leaderboards in one `leaderboard` table
//!   (`IsTournament()` discriminates, and `LeaderboardRecordDelete` rejects
//!   tournament ids); this port keeps the two stores apart, so that guard is
//!   a no-op here — tournament ids are simply not leaderboards;
//! - leaderboard creation is not part of the oracle's public API (console /
//!   migrate creates them); the store exposes `leaderboard_create` for tests
//!   and ops, validating the operator and the reset schedule;
//! - cursors are the house's plain last-owner-id strings rather than the
//!   oracle's gob-encoded (leaderboard, expiry, score, subscore, owner, rank,
//!   direction) tuples, so prev-page direction and the oracle's
//!   invalid-cursor 400s do not exist here (an unknown cursor pages to an
//!   empty result);
//! - `rank` / `rank_count` come from the oracle's rank cache; this store
//!   reports the owner batch's length as `rank_count` and carries no per-record
//!   rank;
//! - the record wire shape is the lean store field set (`expiry` plus
//!   `create_time`; no `max_num_score` — the leaderboard model has no such
//!   field to copy, and the cap only ever applied through tournament joins);
//!   timestamps are unix seconds, matching the rest of this port rather than
//!   the oracle's REST ISO strings.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::tournament::Cron;
use crate::{OP_DECREMENT, OP_INCREMENT, OP_NO_OVERRIDE, OP_SET, SORT_ASC};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Leaderboard {
    pub id: String,
    pub sort_order: u32,
    pub operator: u8,
    pub metadata: String,
    pub authoritative: bool,
    /// Cron reset schedule; `None` is a plain (never-resetting) board whose
    /// records all live under expiry 0.
    pub reset_schedule: Option<String>,
    pub create_time: i64,
}

/// A leaderboard as the client-facing surfaces return it: the stored row plus
/// the computed `prev_reset` / `next_reset` the proto declares.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardView {
    pub id: String,
    pub sort_order: u32,
    pub operator: u8,
    pub prev_reset: i64,
    pub next_reset: i64,
    pub metadata: String,
    pub create_time: i64,
    pub authoritative: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardRecord {
    pub owner_id: String,
    pub username: String,
    pub score: i64,
    pub subscore: i64,
    pub metadata: String,
    pub num_score: u32,
    pub expiry: i64,
    pub create_time: i64,
    pub update_time: i64,
}

#[derive(Default)]
struct LbState {
    boards: HashMap<String, Leaderboard>,
    recs: HashMap<String, Vec<LeaderboardRecord>>,
}

fn view(lb: &Leaderboard, now: i64) -> LeaderboardView {
    let (prev_reset, next_reset) = match lb.reset_schedule.as_deref().and_then(Cron::parse) {
        Some(c) => (c.last(now), c.next(now)),
        None => (0, 0),
    };
    LeaderboardView {
        id: lb.id.clone(),
        sort_order: lb.sort_order,
        operator: lb.operator,
        prev_reset,
        next_reset,
        metadata: lb.metadata.clone(),
        create_time: lb.create_time,
        authoritative: lb.authoritative,
    }
}

/// The oracle's `calculateExpiryOverride` for a plain leaderboard: the next
/// reset when scheduled, 0 otherwise (always possible — a board's next reset
/// is by definition in the future).
fn current_expiry(lb: &Leaderboard, now: i64) -> i64 {
    lb.reset_schedule
        .as_deref()
        .and_then(Cron::parse)
        .map(|c| c.next(now))
        .unwrap_or(0)
}

/// The oracle's `ORDER BY score, subscore, owner_id` (ASC ascending, DESC the
/// same columns descending).
fn sort_records(recs: &mut [LeaderboardRecord], sort_order: u32) {
    recs.sort_by(|a, b| {
        if sort_order == SORT_ASC {
            a.score
                .cmp(&b.score)
                .then(a.subscore.cmp(&b.subscore))
                .then(a.owner_id.cmp(&b.owner_id))
        } else {
            b.score
                .cmp(&a.score)
                .then(b.subscore.cmp(&a.subscore))
                .then(b.owner_id.cmp(&b.owner_id))
        }
    });
}

#[derive(Default)]
pub struct LeaderboardStore {
    state: Mutex<LbState>,
}

impl LeaderboardStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Store-level create (the oracle creates leaderboards through console /
    /// migrate, never through the public API): validates the operator and the
    /// reset schedule, then stamps `create_time`.
    pub fn leaderboard_create(&self, mut lb: Leaderboard, now: i64) -> Result<LeaderboardView, String> {
        if lb.operator > OP_DECREMENT {
            return Err("leaderboard-invalid-operator".into());
        }
        if lb.reset_schedule.is_some()
            && Cron::parse(lb.reset_schedule.as_deref().unwrap()).is_none()
        {
            return Err("leaderboard-invalid-schedule".into());
        }
        lb.create_time = now;
        let v = view(&lb, now);
        self.state.lock().unwrap().boards.insert(lb.id.clone(), lb);
        Ok(v)
    }

    pub fn leaderboard_get(&self, ids: &[String], now: i64) -> Vec<LeaderboardView> {
        let s = self.state.lock().unwrap();
        ids.iter()
            .filter_map(|id| s.boards.get(id).map(|lb| view(lb, now)))
            .collect()
    }

    /// `LeaderboardRecordWrite`: the authoritative gate, then the operator
    /// with the oracle's no-op filters. A filter-passing update bumps
    /// `num_score`; a no-op reads the row back as is; an insert seeds the
    /// absolute values (decrement seeds 0/0) with `num_score` 1.
    #[allow(clippy::too_many_arguments)]
    pub fn leaderboard_write(
        &self,
        id: &str,
        owner: &str,
        username: &str,
        score: i64,
        subscore: i64,
        metadata: &str,
        override_op: u8,
        now: i64,
    ) -> Result<LeaderboardRecord, String> {
        let mut s = self.state.lock().unwrap();
        let lb = s.boards.get(id).ok_or("leaderboard-not-found")?.clone();
        if lb.authoritative {
            return Err("authoritative".into());
        }
        let expiry = current_expiry(&lb, now);
        let op = if override_op != OP_NO_OVERRIDE {
            if override_op > OP_DECREMENT {
                return Err("invalid-operator".into());
            }
            override_op
        } else {
            lb.operator
        };
        let recs = s.recs.entry(id.to_string()).or_default();
        let idx = recs.iter().position(|r| r.owner_id == owner && r.expiry == expiry);
        let mut rec = match idx {
            Some(i) => recs[i].clone(),
            None => {
                let (seed_score, seed_sub) =
                    if op == OP_DECREMENT { (0, 0) } else { (score, subscore) };
                LeaderboardRecord {
                    owner_id: owner.to_string(),
                    username: username.to_string(),
                    score: seed_score,
                    subscore: seed_sub,
                    metadata: if metadata.is_empty() {
                        "{}".to_string()
                    } else {
                        metadata.to_string()
                    },
                    num_score: 1,
                    expiry,
                    create_time: now,
                    update_time: now,
                }
            }
        };
        if let Some(i) = idx {
            // The operator only lands when the no-op filter passes.
            let (new_score, new_sub, changed) = match op {
                OP_INCREMENT => {
                    (rec.score + score, rec.subscore + subscore, score != 0 || subscore != 0)
                }
                OP_DECREMENT => (
                    (rec.score - score).max(0),
                    (rec.subscore - subscore).max(0),
                    score != 0 || subscore != 0,
                ),
                OP_SET => (score, subscore, rec.score != score || rec.subscore != subscore),
                _ => {
                    if lb.sort_order == SORT_ASC {
                        (
                            rec.score.min(score),
                            rec.subscore.min(subscore),
                            rec.score > score || rec.subscore > subscore,
                        )
                    } else {
                        (
                            rec.score.max(score),
                            rec.subscore.max(subscore),
                            rec.score < score || rec.subscore < subscore,
                        )
                    }
                }
            };
            if !changed {
                // No-op: the oracle reads the row back as is.
                return Ok(rec);
            }
            rec.score = new_score;
            rec.subscore = new_sub;
            rec.num_score += 1;
            if !metadata.is_empty() {
                rec.metadata = metadata.to_string();
            }
            if !username.is_empty() {
                rec.username = username.to_string();
            }
            rec.update_time = now;
            recs[i] = rec.clone();
        } else {
            recs.push(rec.clone());
        }
        Ok(rec)
    }

    /// `LeaderboardRecordsList`: the main page (sort order, owner-id cursor,
    /// limit) plus the limit-less `owner_ids` batch, both restricted to the
    /// current iteration's expiry like the oracle's `expiry_time = $2`
    /// queries.
    pub fn leaderboard_records(
        &self,
        id: &str,
        owner_ids: &[String],
        limit: usize,
        cursor: &str,
        now: i64,
    ) -> Result<(Vec<LeaderboardRecord>, Vec<LeaderboardRecord>, String), String> {
        let s = self.state.lock().unwrap();
        let lb = s.boards.get(id).ok_or("leaderboard-not-found")?;
        let expiry = current_expiry(lb, now);
        let sort_order = lb.sort_order;
        let current: Vec<LeaderboardRecord> = s
            .recs
            .get(id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.expiry == expiry)
            .collect();
        let mut recs = current.clone();
        sort_records(&mut recs, sort_order);
        if !cursor.is_empty() {
            match recs.iter().position(|r| r.owner_id == cursor) {
                Some(p) => recs = recs[p + 1..].to_vec(),
                None => recs = Vec::new(),
            }
        }
        let total = recs.len();
        if limit > 0 && recs.len() > limit {
            recs.truncate(limit);
        }
        let next_cursor = if limit > 0 && total > limit {
            recs.last().map(|r| r.owner_id.clone()).unwrap_or_default()
        } else {
            String::new()
        };
        let owner_records = if owner_ids.is_empty() {
            Vec::new()
        } else {
            let mut batch: Vec<LeaderboardRecord> = current
                .into_iter()
                .filter(|r| owner_ids.iter().any(|o| o == &r.owner_id))
                .collect();
            sort_records(&mut batch, sort_order);
            batch
        };
        Ok((recs, owner_records, next_cursor))
    }

    /// `LeaderboardRecordDelete`: removes the caller's own record for the
    /// current iteration; authoritative boards refuse (`authoritative`); a
    /// missing row is a silent success (leaderboards carry no size to adjust).
    pub fn leaderboard_record_delete(&self, id: &str, owner: &str, now: i64) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        let schedule = {
            let lb = s.boards.get(id).ok_or("leaderboard-not-found")?;
            if lb.authoritative {
                return Err("authoritative".into());
            }
            lb.reset_schedule.clone()
        };
        let expiry = schedule
            .as_deref()
            .and_then(Cron::parse)
            .map(|c| c.next(now))
            .unwrap_or(0);
        if let Some(recs) = s.recs.get_mut(id) {
            if let Some(pos) = recs.iter().position(|r| r.owner_id == owner && r.expiry == expiry) {
                recs.remove(pos);
            }
        }
        Ok(())
    }

    /// `LeaderboardRecordsHaystack` mirror: the owner's record plus its
    /// neighbours in rank order (up to `limit` records total); an owner without
    /// a record gets an empty window.
    pub fn leaderboard_records_around(
        &self,
        id: &str,
        owner: &str,
        limit: usize,
        now: i64,
    ) -> Result<Vec<LeaderboardRecord>, String> {
        let s = self.state.lock().unwrap();
        let lb = s.boards.get(id).ok_or("leaderboard-not-found")?;
        let expiry = current_expiry(lb, now);
        let sort_order = lb.sort_order;
        let mut recs: Vec<LeaderboardRecord> = s
            .recs
            .get(id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.expiry == expiry)
            .collect();
        sort_records(&mut recs, sort_order);
        let Some(pos) = recs.iter().position(|r| r.owner_id == owner) else {
            return Ok(Vec::new());
        };
        // the owner plus up to `limit - 1` records ranked ahead of it
        let start = pos.saturating_add(1).saturating_sub(limit);
        let end = (start + limit).min(recs.len());
        Ok(recs[start..end].to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OP_BEST, SORT_DESC};

    fn board(id: &str) -> Leaderboard {
        Leaderboard {
            id: id.into(),
            sort_order: SORT_DESC,
            operator: OP_BEST,
            metadata: String::new(),
            authoritative: false,
            reset_schedule: None,
            create_time: 0,
        }
    }

    #[test]
    fn create_validates_operator_and_schedule() {
        let st = LeaderboardStore::new();
        let mut lb = board("bad");
        lb.operator = 9;
        assert!(st.leaderboard_create(lb, 0).is_err());
        let mut lb = board("bad2");
        lb.reset_schedule = Some("not a cron".into());
        assert!(st.leaderboard_create(lb, 0).is_err());
        assert!(st.leaderboard_create(board("ok"), 0).is_ok());
        let v = st.leaderboard_get(&["ok".into()], 0).remove(0);
        assert_eq!(v.id, "ok");
        assert_eq!((v.prev_reset, v.next_reset), (0, 0));
    }

    #[test]
    fn write_operator_semantics_and_noop_filters() {
        let st = LeaderboardStore::new();
        st.leaderboard_create(board("lb"), 1000).unwrap();
        let now = 1000;
        // best desc: higher wins; a worse submission is a no-op read-back
        let r1 = st.leaderboard_write("lb", "u1", "one", 10, 0, "", OP_BEST, now).unwrap();
        assert_eq!((r1.score, r1.num_score), (10, 1)); // column default seeds the first write
        let r2 = st.leaderboard_write("lb", "u1", "one", 5, 0, "", OP_NO_OVERRIDE, now).unwrap();
        assert_eq!((r2.score, r2.num_score), (10, 1)); // no-op: unchanged, not bumped
        let r3 = st.leaderboard_write("lb", "u1", "one", 20, 0, "", OP_NO_OVERRIDE, now).unwrap();
        assert_eq!((r3.score, r3.num_score), (20, 2)); // filter-passing update bumps num_score
        // increment: zero delta is a no-op, nonzero adds
        let r4 = st.leaderboard_write("lb", "u1", "one", 0, 0, "", OP_INCREMENT, now).unwrap();
        assert_eq!((r4.score, r4.num_score), (20, 2));
        let r5 = st.leaderboard_write("lb", "u1", "one", 5, 0, "", OP_INCREMENT, now).unwrap();
        assert_eq!((r5.score, r5.num_score), (25, 3));
        // set: identical is a no-op, different replaces
        let r6 = st.leaderboard_write("lb", "u1", "one", 30, 0, "", OP_SET, now).unwrap();
        assert_eq!((r6.score, r6.num_score), (30, 4));
        let r7 = st.leaderboard_write("lb", "u1", "one", 30, 0, "", OP_SET, now).unwrap();
        assert_eq!((r7.score, r7.num_score), (30, 4)); // no-op
        // decrement clamps at 0 (the DB's CHECK score >= 0)
        let r8 = st.leaderboard_write("lb", "u1", "one", 100, 0, "", crate::OP_DECREMENT, now).unwrap();
        assert_eq!(r8.score, 0);
        // a fresh decrement INSERT seeds 0/0
        let r9 = st.leaderboard_write("lb", "u2", "", 50, 0, "", crate::OP_DECREMENT, now).unwrap();
        assert_eq!(r9.score, 0);
        // metadata coalesces: an empty update keeps the stored value; an
        // insert with no metadata stores the '{}' default
        st.leaderboard_write("lb", "u1", "one", 1, 0, "{\"a\":1}", OP_SET, now).unwrap();
        let r10 = st.leaderboard_write("lb", "u1", "one", 2, 0, "", OP_SET, now).unwrap();
        assert_eq!(r10.metadata, "{\"a\":1}");
        let r11 = st.leaderboard_write("lb", "u3", "", 1, 0, "", OP_SET, now).unwrap();
        assert_eq!(r11.metadata, "{}");
    }

    #[test]
    fn authoritative_and_not_found_gates() {
        let st = LeaderboardStore::new();
        st.leaderboard_create(board("auth"), 1000).unwrap();
        let mut lb = board("a2");
        lb.authoritative = true;
        st.leaderboard_create(lb, 1000).unwrap();
        // a normal board accepts the write
        st.leaderboard_write("auth", "u1", "", 5, 0, "", OP_SET, 1000).unwrap();
        assert_eq!(
            st.leaderboard_write("a2", "u1", "", 5, 0, "", OP_SET, 1000).unwrap_err(),
            "authoritative"
        );
        assert_eq!(
            st.leaderboard_record_delete("a2", "u1", 1000).unwrap_err(),
            "authoritative"
        );
        assert_eq!(
            st.leaderboard_write("ghost", "u1", "", 5, 0, "", OP_SET, 1000).unwrap_err(),
            "leaderboard-not-found"
        );
        assert_eq!(
            st.leaderboard_record_delete("ghost", "u1", 1000).unwrap_err(),
            "leaderboard-not-found"
        );
        // invalid operator override (checked after the authoritative gate)
        assert_eq!(
            st.leaderboard_write("auth", "u1", "", 5, 0, "", 9, 1000).unwrap_err(),
            "invalid-operator"
        );
    }

    #[test]
    fn records_page_cursor_and_owner_batch() {
        let st = LeaderboardStore::new();
        st.leaderboard_create(board("lb"), 1000).unwrap();
        for (u, s) in [("a", 10), ("b", 20), ("c", 30)] {
            st.leaderboard_write("lb", u, "", s, 0, "", OP_NO_OVERRIDE, 1000).unwrap();
        }
        // desc: c(30), b(20), a(10)
        let (recs, owner_recs, next) = st.leaderboard_records("lb", &[], 2, "", 1000).unwrap();
        assert_eq!(
            recs.iter().map(|r| r.owner_id.as_str()).collect::<Vec<_>>(),
            vec!["c", "b"]
        );
        assert_eq!(next, "b");
        assert!(owner_recs.is_empty());
        let (recs2, _, _) = st.leaderboard_records("lb", &[], 2, "b", 1000).unwrap();
        assert_eq!(
            recs2.iter().map(|r| r.owner_id.as_str()).collect::<Vec<_>>(),
            vec!["a"]
        );
        // owner batch (sorted, limit-less)
        let (_, owner_recs, _) =
            st.leaderboard_records("lb", &["a".to_string(), "c".to_string()], 0, "", 1000).unwrap();
        assert_eq!(
            owner_recs.iter().map(|r| r.owner_id.as_str()).collect::<Vec<_>>(),
            vec!["c", "a"]
        );
        // unknown cursor → empty page (house divergence)
        let (recs3, _, _) = st.leaderboard_records("lb", &[], 10, "zzz", 1000).unwrap();
        assert!(recs3.is_empty());
    }

    #[test]
    fn scheduled_board_records_rotate_with_the_reset() {
        let st = LeaderboardStore::new();
        let mut lb = board("hourly");
        lb.reset_schedule = Some("0 * * * *".into()); // on the hour
        st.leaderboard_create(lb, 0).unwrap();
        // 01:00 (3600): the iteration's expiry is the next reset, 02:00
        st.leaderboard_write("hourly", "u1", "", 5, 0, "", OP_SET, 3600).unwrap();
        let (recs, _, _) = st.leaderboard_records("hourly", &[], 10, "", 3600).unwrap();
        assert_eq!(recs.len(), 1);
        // 02:00 (7200): a new iteration — the old row is not listed
        let (recs, _, _) = st.leaderboard_records("hourly", &[], 10, "", 7200).unwrap();
        assert!(recs.is_empty());
        // the delete targets the current iteration's row
        assert_eq!(st.leaderboard_record_delete("hourly", "u1", 3600).unwrap(), ());
        let (recs, _, _) = st.leaderboard_records("hourly", &[], 10, "", 3600).unwrap();
        assert!(recs.is_empty());
    }

    #[test]
    fn records_around_window() {
        let st = LeaderboardStore::new();
        st.leaderboard_create(board("aro"), 1000).unwrap();
        for (u, s) in [("a", 10), ("b", 20), ("c", 30), ("d", 40)] {
            st.leaderboard_write("aro", u, "", s, 0, "", OP_NO_OVERRIDE, 1000).unwrap();
        }
        let win = st.leaderboard_records_around("aro", "b", 3, 1000).unwrap();
        // desc order d,c,b,a; the window around b within 3 = d,c,b
        assert_eq!(
            win.iter().map(|r| r.owner_id.as_str()).collect::<Vec<_>>(),
            vec!["d", "c", "b"]
        );
        assert!(st.leaderboard_records_around("aro", "zzz", 10, 1000).unwrap().is_empty());
        assert_eq!(
            st.leaderboard_records_around("ghost", "b", 10, 1000).unwrap_err(),
            "leaderboard-not-found"
        );
    }
}