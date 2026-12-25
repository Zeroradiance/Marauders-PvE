//! Tournament store — the port of Nakama's `core_tournament.go` +
//! `api_tournament.go` semantics onto the compact in-memory `CoreService`.
//!
//! Ported faithfully from the oracle (references/nakama): the deadline
//! calculator (`calculateTournamentDeadlines`, both the cron-reset and the
//! fixed start/duration branches, including the start-after-end-cap and
//! end-time caps), `parseTournament`'s computed fields (can_enter /
//! start_active / end_active / next_reset), `TournamentJoin` (join-required
//! window + max-size), `TournamentRecordWrite` (operator semantics
//! best/asc-desc/set/increment/decrement, max-num-score cap, join-required,
//! first-write size bump), and the list/get/records surfaces. The cron
//! expression support is a minimal 5-field mirror of `cronexpr` (minute
//! granularity, Vixie dom/dow OR rule) validated against the oracle's own
//! deadline tests (`core_tournament_test.go`).
//!
//! State is in-memory like the rest of `CoreState`; persistent backing lands
//! with the storage/edition phases (same as leaderboards today).

use serde::{Deserialize, Serialize};

use super::CoreService;

// --- cron (minimal cronexpr mirror, minute granularity) ---

/// Which fields of the day the schedule restricts (for the Vixie dom/dow OR
/// rule: when both day-of-month and day-of-week are restricted, a day matches
/// if EITHER matches).
#[derive(Debug, Clone)]
pub struct Cron {
    minute: Vec<bool>,
    hour: Vec<bool>,
    dom: Vec<bool>,
    month: Vec<bool>,
    dow: Vec<bool>,
    dom_restricted: bool,
    dow_restricted: bool,
}

fn field_set(spec: &str, len: usize, lo: u32, hi: u32) -> Option<(Vec<bool>, bool)> {
    let mut set = vec![false; len];
    let mut restricted = false;
    for term in spec.split(',') {
        let term = term.trim();
        if term.is_empty() {
            return None;
        }
        let (base, step) = match term.split_once('/') {
            Some((b, s)) => {
                let n: u32 = s.parse().ok()?;
                if n == 0 {
                    return None;
                }
                (b, n)
            }
            None => (term, 1),
        };
        let (a, b) = match base {
            "*" => (lo, hi),
            _ => {
                let _ = restricted;
                restricted = true;
                match base.split_once('-') {
                    Some((x, y)) => (x.parse::<u32>().ok()?, y.parse::<u32>().ok()?),
                    None => {
                        let v = base.parse::<u32>().ok()?;
                        if step == 1 {
                            (v, v)
                        } else {
                            (v, hi)
                        }
                    }
                }
            }
        };
        if a < lo || b > hi || a > b {
            return None;
        }
        for v in (a..=b).step_by(step as usize) {
            set[v as usize] = true;
        }
    }
    Some((set, restricted))
}

impl Cron {
    /// Parse a 5-field schedule: `minute hour day-of-month month day-of-week`.
    pub fn parse(spec: &str) -> Option<Cron> {
        let f: Vec<&str> = spec.split_whitespace().collect();
        if f.len() != 5 {
            return None;
        }
        // sets are indexed by raw value (dom/month are 1-based, hence the +1)
        let (minute, _) = field_set(f[0], 60, 0, 59)?;
        let (hour, _) = field_set(f[1], 24, 0, 23)?;
        let (dom, dom_restricted) = field_set(f[2], 32, 1, 31)?;
        let (month, _) = field_set(f[3], 13, 1, 12)?;
        let (mut dow, dow_restricted) = field_set(f[4], 8, 0, 6)?;
        if dow_restricted && f[4].contains('7') {
            dow[0] = true; // 7 = Sunday in classic cron
        }
        Some(Cron { minute, hour, dom, month, dow, dom_restricted, dow_restricted })
    }

    fn day_matches(&self, y: i64, m: usize, d: usize) -> bool {
        if !self.month[m] {
            return false;
        }
        let dow = ((days_from_civil(y, m as u32, d as u32) + 4).rem_euclid(7)) as usize;
        let dom_ok = self.dom[d];
        let dow_ok = self.dow[dow];
        if self.dom_restricted && self.dow_restricted {
            dom_ok || dow_ok
        } else {
            dom_ok && dow_ok
        }
    }

    /// The first scheduled time strictly after `t` (unix seconds, UTC).
    pub fn next(&self, t: i64) -> i64 {
        let (mut y, mut m, mut d) = civil_from_days(t.div_euclid(86400));
        for _ in 0..400 {
            if self.day_matches(y, m, d) {
                let mut found = None;
                for h in 0..24 {
                    for mi in 0..60 {
                        let cand = civil_days(y, m, d) * 86400 + h as i64 * 3600 + mi as i64 * 60;
                        if cand > t {
                            if self.minute[mi as usize] && self.hour[h as usize] {
                                found = Some(cand);
                                break;
                            }
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if let Some(v) = found {
                    return v;
                }
            }
            // advance to the next day
            let (y2, m2, d2) = next_day(y, m, d);
            y = y2;
            m = m2;
            d = d2;
        }
        t + 86400
    }

    /// The first `n` scheduled times strictly after `t`.
    pub fn next_n(&self, t: i64, n: usize) -> Vec<i64> {
        let mut out = Vec::with_capacity(n);
        let mut cur = t;
        for _ in 0..n {
            cur = self.next(cur);
            out.push(cur);
        }
        out
    }

    /// The most recent scheduled time at or before `t`.
    pub fn last(&self, t: i64) -> i64 {
        let (mut y, mut m, mut d) = civil_from_days(t.div_euclid(86400));
        for _ in 0..400 {
            if self.day_matches(y, m, d) {
                let mut found = None;
                for h in (0..24).rev() {
                    for mi in (0..60).rev() {
                        let cand = civil_days(y, m, d) * 86400 + h as i64 * 3600 + mi as i64 * 60;
                        if cand <= t && self.minute[mi as usize] && self.hour[h as usize] {
                            found = Some(cand);
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if let Some(v) = found {
                    return v;
                }
            }
            let (y2, m2, d2) = prev_day(y, m, d);
            y = y2;
            m = m2;
            d = d2;
        }
        t
    }
}

fn civil_days(y: i64, m: usize, d: usize) -> i64 {
    days_from_civil(y, m as u32, d as u32)
}

/// Howard Hinnant's days_from_civil (UTC day number, 1970-01-01 = 0).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// UTC day number (1970-01-01 = 0) to (year, month, day).
pub fn civil_from_days(z: i64) -> (i64, usize, usize) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as usize;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as usize;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn next_day(y: i64, m: usize, d: usize) -> (i64, usize, usize) {
    let mdays = [31, if is_leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if d < mdays[m - 1] {
        (y, m, d + 1)
    } else if m < 12 {
        (y, m + 1, 1)
    } else {
        (y + 1, 1, 1)
    }
}

fn prev_day(y: i64, m: usize, d: usize) -> (i64, usize, usize) {
    let mdays = [31, if is_leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if d > 1 {
        (y, m, d - 1)
    } else if m > 1 {
        let pm = m - 1;
        let pd = mdays[pm - 1];
        (y, pm, pd)
    } else {
        let py = y - 1;
        let pd = if is_leap(py) { 366 } else { 365 };
        (py, 12, pd)
    }
}

// --- tournament model ---

/// Write-record operator (mirrors the oracle's `Operator` enum; values kept
/// identical so wire numbers line up).
pub const OP_NO_OVERRIDE: u8 = 0;
pub const OP_BEST: u8 = 1;
pub const OP_SET: u8 = 2;
pub const OP_INCREMENT: u8 = 3;
pub const OP_DECREMENT: u8 = 4;

/// Sort orders (proto: ASC = 0, DESC = 1).
pub const SORT_ASC: u32 = 0;
pub const SORT_DESC: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tournament {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: u32,
    pub sort_order: u32,
    pub operator: u8,
    pub size: u32,
    pub max_size: u32,
    pub max_num_score: u32,
    pub start_time: i64,
    pub end_time: i64,
    pub duration: i64,
    pub reset_schedule: Option<String>,
    pub metadata: String,
    pub authoritative: bool,
    pub join_required: bool,
    pub create_time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TournamentRecord {
    pub owner_id: String,
    pub username: String,
    pub score: i64,
    pub subscore: i64,
    pub metadata: String,
    pub num_score: u32,
    pub expiry: i64,
    pub update_time: i64,
}

/// A tournament as the client-facing surfaces return it: the stored row plus
/// the computed deadline fields `parseTournament` derives (can_enter,
/// start_active, end_active, next_reset, prev_reset).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TournamentView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: u32,
    pub sort_order: u32,
    pub operator: u8,
    pub size: u32,
    pub max_size: u32,
    pub max_num_score: u32,
    pub can_enter: bool,
    pub start_active: i64,
    pub end_active: i64,
    pub prev_reset: i64,
    pub next_reset: i64,
    pub metadata: String,
    pub create_time: i64,
    pub start_time: i64,
    pub end_time: Option<i64>,
    pub duration: i64,
    pub authoritative: bool,
    pub join_required: bool,
}

/// Port of the oracle's `calculateTournamentDeadlines` — both branches,
/// including the start-after-end cap, the adjacency clamp and the end-time
/// cap. Returns (start_active, end_active, expiry).
pub fn calculate_deadlines(
    start_time: i64,
    end_time: i64,
    duration: i64,
    schedule: Option<&Cron>,
    now: i64,
) -> (i64, i64, i64) {
    if let Some(sched) = schedule {
        let mut start_active = if now < start_time {
            sched.next(start_time)
        } else if sched.next(now - 1) == now {
            // landing squarely on the reset schedule
            now
        } else {
            sched.last(now)
        };
        let mut end_active = start_active + duration;
        let mut expiry = sched.next(start_active);
        if end_active > expiry {
            end_active = expiry;
        }
        if start_time > end_active {
            // start falls after the current iteration but before the next reset
            let s = sched.next_n(start_time, 2);
            start_active = s[0];
            end_active = start_active + duration;
            expiry = s[1];
            if end_active > expiry {
                end_active = expiry;
            }
        } else if start_time > start_active {
            start_active = start_time;
        }
        if end_time > 0 && expiry > end_time {
            expiry = end_time;
            if end_active > expiry {
                end_active = expiry;
            }
        }
        (start_active, end_active, expiry)
    } else {
        let mut end_active = start_time + duration;
        let expiry = end_time;
        if end_time > 0 && end_active > end_time {
            end_active = end_time;
        }
        (start_time, end_active, expiry)
    }
}

fn view(t: &Tournament, now: i64) -> TournamentView {
    let sched = t.reset_schedule.as_deref().and_then(Cron::parse);
    let (start_active, end_active, next_reset) =
        calculate_deadlines(t.start_time, t.end_time, t.duration, sched.as_ref(), now);
    let mut can_enter = true;
    if start_active > now || (end_active != 0 && end_active < now) {
        can_enter = false;
    }
    if can_enter && t.max_size > 0 && t.size >= t.max_size {
        can_enter = false;
    }
    let prev_reset = sched.as_ref().map(|s| s.last(now)).unwrap_or(0);
    TournamentView {
        id: t.id.clone(),
        title: t.title.clone(),
        description: t.description.clone(),
        category: t.category,
        sort_order: t.sort_order,
        operator: t.operator,
        size: t.size,
        max_size: t.max_size,
        max_num_score: t.max_num_score,
        can_enter,
        start_active,
        end_active,
        prev_reset,
        next_reset,
        metadata: t.metadata.clone(),
        create_time: t.create_time,
        start_time: t.start_time,
        end_time: if t.end_time > 0 { Some(t.end_time) } else { None },
        duration: t.duration,
        authoritative: t.authoritative,
        join_required: t.join_required,
    }
}

fn sort_records(recs: &mut [TournamentRecord], sort_order: u32) {
    recs.sort_by(|a, b| {
        let ord = if sort_order == SORT_ASC {
            a.score.cmp(&b.score).then(a.subscore.cmp(&b.subscore))
        } else {
            b.score.cmp(&a.score).then(b.subscore.cmp(&a.subscore))
        };
        ord.then(a.owner_id.cmp(&b.owner_id))
    });
}

impl CoreService {
    // --- tournaments (port of core_tournament.go) ---

    /// `TournamentCreate`: validate + store. `duration <= 0` and a closed end
    /// not after the start are rejected, mirroring the oracle's guards.
    pub fn tournament_create(&self, mut t: Tournament, now: i64) -> Result<TournamentView, String> {
        if t.duration <= 0 {
            return Err("tournament-invalid-duration".into());
        }
        if t.end_time > 0 && t.end_time <= t.start_time {
            return Err("tournament-invalid-window".into());
        }
        if t.reset_schedule.is_some() && Cron::parse(t.reset_schedule.as_deref().unwrap()).is_none() {
            return Err("tournament-invalid-schedule".into());
        }
        t.create_time = now;
        let v = view(&t, now);
        self.state.lock().unwrap().tournaments.insert(t.id.clone(), t);
        Ok(v)
    }

    pub fn tournament_get(&self, ids: &[String], now: i64) -> Vec<TournamentView> {
        let s = self.state.lock().unwrap();
        ids.iter().filter_map(|id| s.tournaments.get(id).map(|t| view(t, now))).collect()
    }

    /// `TournamentsList`: category window + start-time window, ordered by
    /// start time then id, owner-free cursor paging (cursor = last id seen).
    pub fn tournament_list(
        &self,
        category_start: u32,
        category_end: u32,
        start_after: i64,
        start_before: i64,
        limit: usize,
        cursor: &str,
        now: i64,
    ) -> (Vec<TournamentView>, String) {
        let s = self.state.lock().unwrap();
        let mut ts: Vec<&Tournament> = s.tournaments.values().collect();
        ts.sort_by(|a, b| a.start_time.cmp(&b.start_time).then(a.id.cmp(&b.id)));
        let mut out = Vec::new();
        let mut next_cursor = String::new();
        let mut emitted = 0;
        for t in ts {
            if category_start != 0 && t.category < category_start {
                continue;
            }
            if category_end != 0 && t.category > category_end {
                continue;
            }
            if start_after != 0 && t.start_time < start_after {
                continue;
            }
            if start_before != 0 && t.start_time > start_before {
                continue;
            }
            if !cursor.is_empty() && t.id.as_str() <= cursor {
                continue;
            }
            if emitted >= limit {
                next_cursor = out.last().map(|v: &TournamentView| v.id.clone()).unwrap_or_default();
                break;
            }
            out.push(view(t, now));
            emitted += 1;
        }
        if out.len() == limit && emitted == limit {
            next_cursor = out.last().map(|v| v.id.clone()).unwrap_or_default();
        }
        (out, next_cursor)
    }

    pub fn tournament_delete(&self, id: &str) -> bool {
        let mut s = self.state.lock().unwrap();
        s.trecs.remove(id);
        s.tournaments.remove(id).is_some()
    }

    /// `TournamentRecordDelete`: removes the caller's own record for the
    /// current iteration. The oracle rejects authoritative tournaments
    /// (`authoritative` — its `caller != uuid.Nil` guard always holds on the
    /// native surface); a missing row is a silent success; a successful
    /// delete under `max_size` decrements the tournament's `size`.
    pub fn tournament_record_delete(&self, id: &str, owner: &str, now: i64) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        let (schedule, start_time, end_time, duration, max_size) = {
            let t = s.tournaments.get(id).ok_or("tournament-not-found")?;
            if t.authoritative {
                return Err("authoritative".into());
            }
            (
                t.reset_schedule.clone(),
                t.start_time,
                t.end_time,
                t.duration,
                t.max_size,
            )
        };
        let sched = schedule.as_deref().and_then(Cron::parse);
        let (_, _, expiry) =
            calculate_deadlines(start_time, end_time, duration, sched.as_ref(), now);
        let mut removed = false;
        if let Some(recs) = s.trecs.get_mut(id) {
            if let Some(pos) = recs.iter().position(|r| r.owner_id == owner && r.expiry == expiry) {
                recs.remove(pos);
                removed = true;
            }
        }
        if removed && max_size > 0 {
            if let Some(t) = s.tournaments.get_mut(id) {
                t.size = t.size.saturating_sub(1);
            }
        }
        Ok(())
    }

    /// `TournamentJoin`: join-required tournaments only; outside the active
    /// window → `outside-duration`; first join bumps `size` under `max_size`
    /// (the oracle's tx-rolled-back insert is equivalent to this pre-check);
    /// re-join is a no-op.
    pub fn tournament_join(
        &self,
        id: &str,
        owner: &str,
        username: &str,
        now: i64,
    ) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        let (join_required, schedule, start_time, end_time, duration, max_size, size) = {
            let t = s.tournaments.get(id).ok_or("tournament-not-found")?;
            (
                t.join_required,
                t.reset_schedule.clone(),
                t.start_time,
                t.end_time,
                t.duration,
                t.max_size,
                t.size,
            )
        };
        if !join_required {
            return Ok(());
        }
        let sched = schedule.as_deref().and_then(Cron::parse);
        let (_, end_active, expiry) =
            calculate_deadlines(start_time, end_time, duration, sched.as_ref(), now);
        if end_active <= now {
            return Err("outside-duration".into());
        }
        let dup = s
            .trecs
            .get(id)
            .map(|recs| recs.iter().any(|r| r.owner_id == owner && r.expiry == expiry))
            .unwrap_or(false);
        if dup {
            return Ok(()); // already joined this iteration
        }
        if max_size > 0 && size >= max_size {
            return Err("max-size-reached".into());
        }
        s.tournaments.get_mut(id).unwrap().size += 1;
        s.trecs.entry(id.to_string()).or_default().push(TournamentRecord {
            owner_id: owner.to_string(),
            username: username.to_string(),
            score: 0,
            subscore: 0,
            metadata: String::new(),
            num_score: 0,
            expiry,
            update_time: now,
        });
        Ok(())
    }

    /// `TournamentRecordWrite`: the oracle's gate order — authoritative
    /// tournaments reject non-authoritative callers (`authoritative`), writes
    /// outside the active iteration window are rejected (`outside-duration`),
    /// then operator semantics (best follows sort order; set/increment/
    /// decrement, decrement clamped at 0), the join-required gate, the max-
    /// num-score cap (`write-max-num-score-reached`), and the first-write size
    /// bump under `max_size`. Records expire with the current iteration
    /// (`expiry`), mirroring the oracle's per-iteration rows.
    #[allow(clippy::too_many_arguments)]
    pub fn tournament_write(
        &self,
        id: &str,
        owner: &str,
        username: &str,
        score: i64,
        subscore: i64,
        metadata: &str,
        override_op: u8,
        now: i64,
    ) -> Result<TournamentRecord, String> {
        let mut s = self.state.lock().unwrap();
        let t = s.tournaments.get(id).ok_or("tournament-not-found")?.clone();
        // The oracle gates non-authoritative callers out of authoritative
        // tournaments before any deadline work.
        if t.authoritative {
            return Err("authoritative".into());
        }
        let sched = t.reset_schedule.as_deref().and_then(Cron::parse);
        let (start_active, end_active, expiry) =
            calculate_deadlines(t.start_time, t.end_time, t.duration, sched.as_ref(), now);
        // Writes only land inside the active iteration window.
        if start_active > now || end_active <= now {
            return Err("outside-duration".into());
        }
        let op = if override_op != OP_NO_OVERRIDE { override_op } else { t.operator };

        let idx = s
            .trecs
            .get(id)
            .and_then(|recs| recs.iter().position(|r| r.owner_id == owner && r.expiry == expiry));
        if t.join_required && idx.is_none() {
            return Err("write-join-required".into());
        }
        let new_num = s
            .trecs
            .get(id)
            .and_then(|recs| idx.map(|i| recs[i].num_score + 1))
            .unwrap_or(1);
        if t.max_num_score > 0 && new_num > t.max_num_score {
            return Err("write-max-num-score-reached".into());
        }
        // first-write size bump under max_size
        let bump_size = t.max_size > 0 && idx.is_none();
        if bump_size {
            if s.tournaments.get(id).map(|t| t.size >= t.max_size).unwrap_or(true) {
                return Err("max-size-reached".into());
            }
            s.tournaments.get_mut(id).unwrap().size += 1;
        }
        let (was_new, rec) = {
            let recs = s.trecs.entry(id.to_string()).or_default();
            recs.entry_match(idx, owner, username, expiry, now)
        };
        if was_new {
            // the oracle's INSERT stores scoreAbs verbatim (the operator only
            // applies to an existing row): set/increment/best seed the value,
            // decrement seeds 0
            if op == OP_DECREMENT {
                rec.score = 0;
                rec.subscore = 0;
            } else {
                rec.score = score;
                rec.subscore = subscore;
            }
        } else {
            match op {
                OP_SET => {
                    rec.score = score;
                    rec.subscore = subscore;
                }
                OP_INCREMENT => {
                    rec.score += score;
                    rec.subscore += subscore;
                }
                OP_DECREMENT => {
                    rec.score = (rec.score - score).max(0);
                    rec.subscore = (rec.subscore - subscore).max(0);
                }
                _ => {
                    // BEST: lower is better on ASC, higher on DESC
                    if t.sort_order == SORT_ASC {
                        rec.score = rec.score.min(score);
                        rec.subscore = rec.subscore.min(subscore);
                    } else {
                        rec.score = rec.score.max(score);
                        rec.subscore = rec.subscore.max(subscore);
                    }
                }
            }
        }
        if !metadata.is_empty() {
            rec.metadata = metadata.to_string();
        }
        if !username.is_empty() {
            rec.username = username.to_string();
        }
        rec.num_score = new_num;
        rec.update_time = now;
        Ok(rec.clone())
    }

    /// `TournamentRecordsList`: records of the tournament in sort order;
    /// `owner_ids` selects the batched owner-records view; cursor = last
    /// owner_id emitted (paging continues after it in sort order). A closed
    /// end time in the past is `outside-duration`, mirroring the oracle.
    pub fn tournament_records(
        &self,
        id: &str,
        owner_ids: &[String],
        limit: usize,
        cursor: &str,
        now: i64,
    ) -> Result<(Vec<TournamentRecord>, String), String> {
        let s = self.state.lock().unwrap();
        let t = s.tournaments.get(id).ok_or("tournament-not-found")?;
        // The oracle's TournamentRecordsList: a closed end time in the past
        // ends the tournament for listing purposes.
        if t.end_time > 0 && t.end_time <= now {
            return Err("outside-duration".into());
        }
        let mut recs: Vec<TournamentRecord> = s.trecs.get(id).cloned().unwrap_or_default();
        let sort_order = s.tournaments[id].sort_order;
        if !owner_ids.is_empty() {
            recs.retain(|r| owner_ids.iter().any(|o| o == &r.owner_id));
        }
        sort_records(&mut recs, sort_order);
        if owner_ids.is_empty() && !cursor.is_empty() {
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
        Ok((recs, next_cursor))
    }

    /// `TournamentRecordsHaystack` mirror: the owner's record plus its
    /// neighbours in rank order (up to `limit` records total).
    pub fn tournament_records_around(
        &self,
        id: &str,
        owner: &str,
        limit: usize,
        now: i64,
    ) -> Result<Vec<TournamentRecord>, String> {
        let s = self.state.lock().unwrap();
        let t = s.tournaments.get(id).ok_or("tournament-not-found")?;
        // The oracle's haystack: an expired iteration simply has no records
        // left to return (an empty list, not an error).
        let sched = t.reset_schedule.as_deref().and_then(Cron::parse);
        let (_, _, expiry) =
            calculate_deadlines(t.start_time, t.end_time, t.duration, sched.as_ref(), now);
        if expiry != 0 && expiry <= now {
            return Ok(Vec::new());
        }
        let sort_order = s.tournaments[id].sort_order;
        let mut recs: Vec<TournamentRecord> = s.trecs.get(id).cloned().unwrap_or_default();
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

/// Vec position helper used by `tournament_write` (keeps the borrow checker
/// happy: the record slot is taken out, mutated, and put back).
trait EntryMatch {
    /// The record for `owner` (pushed fresh when `idx` is none); the bool says
    /// whether the row was created here.
    fn entry_match(
        &mut self,
        idx: Option<usize>,
        owner: &str,
        username: &str,
        expiry: i64,
        now: i64,
    ) -> (bool, &mut TournamentRecord);
}

impl EntryMatch for Vec<TournamentRecord> {
    fn entry_match(
        &mut self,
        idx: Option<usize>,
        owner: &str,
        username: &str,
        expiry: i64,
        now: i64,
    ) -> (bool, &mut TournamentRecord) {
        match idx {
            Some(i) => (false, &mut self[i]),
            None => {
                self.push(TournamentRecord {
                    owner_id: owner.to_string(),
                    username: username.to_string(),
                    score: 0,
                    subscore: 0,
                    metadata: String::new(),
                    num_score: 0,
                    expiry,
                    update_time: now,
                });
                (true, self.last_mut().unwrap())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(id: &str) -> Tournament {
        Tournament {
            id: id.into(),
            title: "cup".into(),
            description: String::new(),
            category: 1,
            sort_order: SORT_DESC,
            operator: OP_BEST,
            size: 0,
            max_size: 0,
            max_num_score: 0,
            start_time: 900,
            end_time: 0,
            duration: 1000,
            reset_schedule: None,
            metadata: String::new(),
            authoritative: false,
            join_required: false,
            create_time: 0,
        }
    }

    /// The four deadline cases from the oracle's core_tournament_test.go,
    /// expected values verbatim.
    #[test]
    fn deadlines_match_oracle_tests() {
        // TestTournamentEveryFourteenDaysFromFirst
        let sched = Cron::parse("0 9 */14 * *").unwrap();
        let (sa, ea, _) = calculate_deadlines(1692090000, 0, 1202400, Some(&sched), 1692608400);
        assert_eq!(sa, 1692090000);
        assert_eq!(ea, 1693292400);
        assert_eq!(sched.next(1692608400), 1693299600);
        // TestTournamentEveryDayMonThruFri
        let sched = Cron::parse("0 22 * * 1-5").unwrap();
        let (sa, ea, _) = calculate_deadlines(1692090000, 0, 7200, Some(&sched), 1692615600);
        assert_eq!(sa, 1692396000);
        assert_eq!(ea, 1692403200);
        assert_eq!(sched.next(1692615600), 1692655200);
        // TestTournamentNowIsResetTime
        let sched = Cron::parse("0 9 14 * *").unwrap();
        let (sa, ea, _) = calculate_deadlines(1692003600, 0, 604800, Some(&sched), 1692003600);
        assert_eq!(sa, 1692003600);
        assert_eq!(ea, 1692608400);
        assert_eq!(sched.next(1692003600), 1694682000);
        // TestTournamentNowIsBeforeStart
        let sched = Cron::parse("0 9 14 * *").unwrap();
        let (sa, ea, _) = calculate_deadlines(1693558800, 0, 604800 * 4, Some(&sched), 1692003600);
        assert_eq!(sa, 1694682000);
        assert_eq!(ea, 1697101200);
    }

    #[test]
    fn fixed_window_deadlines() {
        // no schedule: (start, start+duration capped by end, end)
        let (sa, ea, ex) = calculate_deadlines(100, 500, 1000, None, 200);
        assert_eq!((sa, ea, ex), (100, 500, 500));
        let (sa, ea, ex) = calculate_deadlines(100, 0, 300, None, 200);
        assert_eq!((sa, ea, ex), (100, 400, 0));
    }

    #[test]
    fn join_max_size_and_operator_semantics() {
        let c = CoreService::new();
        let now = 1000;
        let mut t = base("t1");
        t.join_required = true;
        t.max_size = 2;
        let v = c.tournament_create(t, now).unwrap();
        assert!(v.can_enter);
        c.tournament_join("t1", "u1", "one", now).unwrap();
        c.tournament_join("t1", "u1", "one", now).unwrap(); // re-join no-op
        c.tournament_join("t1", "u2", "two", now).unwrap();
        assert_eq!(c.tournament_join("t1", "u3", "three", now), Err("max-size-reached".into()));

        // best (desc): higher wins; increment adds; set replaces; decrement clamps
        c.tournament_write("t1", "u1", "one", 10, 0, "", OP_NO_OVERRIDE, now).unwrap();
        c.tournament_write("t1", "u1", "one", 5, 0, "", OP_NO_OVERRIDE, now).unwrap();
        c.tournament_write("t1", "u2", "two", 20, 0, "", OP_NO_OVERRIDE, now).unwrap();
        let (recs, _) = c.tournament_records("t1", &[], 0, "", now).unwrap();
        assert_eq!(recs[0].owner_id, "u2");
        assert_eq!(recs[0].score, 20);
        assert_eq!(recs[1].owner_id, "u1");
        assert_eq!(recs[1].score, 10);
        c.tournament_write("t1", "u1", "", 3, 0, "", OP_INCREMENT, now).unwrap();
        assert_eq!(c.tournament_records("t1", &["u1".into()], 0, "", now).unwrap().0[0].score, 13);
        c.tournament_write("t1", "u1", "", 99, 0, "", OP_SET, now).unwrap();
        assert_eq!(c.tournament_records("t1", &["u1".into()], 0, "", now).unwrap().0[0].score, 99);
        c.tournament_write("t1", "u2", "", 1000, 0, "", OP_DECREMENT, now).unwrap();
        assert_eq!(c.tournament_records("t1", &["u2".into()], 0, "", now).unwrap().0[0].score, 0);
        // join-required gate: a non-joiner cannot write
        assert_eq!(c.tournament_write("t1", "ghost", "", 5, 0, "", OP_NO_OVERRIDE, now).unwrap_err(),
                   "write-join-required");
    }

    #[test]
    fn join_outside_duration_and_max_num_score() {
        let c = CoreService::new();
        let now = 5000;
        let mut t = base("late");
        t.join_required = true;
        t.start_time = 100;
        t.duration = 100; // ended at 200, now is 5000
        c.tournament_create(t, now).unwrap();
        assert_eq!(c.tournament_join("late", "u1", "", now), Err("outside-duration".into()));

        let mut t2 = base("cap");
        t2.max_num_score = 2;
        c.tournament_create(t2, 1000).unwrap();
        c.tournament_write("cap", "u1", "", 1, 0, "", OP_SET, 1000).unwrap();
        c.tournament_write("cap", "u1", "", 2, 0, "", OP_SET, 1000).unwrap();
        assert_eq!(c.tournament_write("cap", "u1", "", 3, 0, "", OP_SET, 1000).unwrap_err(),
                   "write-max-num-score-reached");
    }

    #[test]
    fn asc_best_and_list_cursor() {
        let c = CoreService::new();
        let now = 1000;
        let mut t = base("asc");
        t.sort_order = SORT_ASC;
        c.tournament_create(t, now).unwrap();
        c.tournament_write("asc", "a", "", 50, 0, "", OP_NO_OVERRIDE, now).unwrap();
        c.tournament_write("asc", "b", "", 10, 0, "", OP_NO_OVERRIDE, now).unwrap();
        c.tournament_write("asc", "c", "", 30, 0, "", OP_NO_OVERRIDE, now).unwrap();
        let (recs, _) = c.tournament_records("asc", &[], 2, "", now).unwrap();
        assert_eq!(recs.iter().map(|r| r.score).collect::<Vec<_>>(), vec![10, 30]);
        let (rest, _) = c.tournament_records("asc", &[], 2, &recs[1].owner_id.clone(), now).unwrap();
        assert_eq!(rest.iter().map(|r| r.score).collect::<Vec<_>>(), vec![50]);

        // list windows + cursor
        let mut t2 = base("t2");
        t2.category = 2;
        t2.start_time = 5000;
        c.tournament_create(t2, now).unwrap();
        let (all, _) = c.tournament_list(0, 0, 0, 0, 10, "", now);
        assert_eq!(all.len(), 2);
        let (vip, _) = c.tournament_list(2, 2, 0, 0, 10, "", now);
        assert_eq!(vip.len(), 1);
        assert_eq!(vip[0].id, "t2");
        let (page1, cur) = c.tournament_list(0, 0, 0, 0, 1, "", now);
        assert_eq!(page1.len(), 1);
        let (page2, _) = c.tournament_list(0, 0, 0, 0, 1, &cur, now);
        assert_eq!(page2.len(), 1);
        assert_ne!(page1[0].id, page2[0].id);
    }

    #[test]
    fn create_validates_and_delete_removes() {
        let c = CoreService::new();
        let mut t = base("bad");
        t.duration = 0;
        assert!(c.tournament_create(t, 0).is_err());
        let mut t = base("bad2");
        t.end_time = 50;
        t.start_time = 100;
        assert!(c.tournament_create(t, 0).is_err());
        let mut t = base("bad3");
        t.reset_schedule = Some("not a cron".into());
        assert!(c.tournament_create(t, 0).is_err());
        c.tournament_create(base("ok"), 0).unwrap();
        assert!(c.tournament_delete("ok"));
        assert!(!c.tournament_delete("ok"));
        assert_eq!(c.tournament_get(&["ok".into()], 0).len(), 0);
    }

    #[test]
    fn records_around_owner() {
        let c = CoreService::new();
        let now = 1000;
        c.tournament_create(base("aro"), now).unwrap();
        for (u, s) in [("a", 10), ("b", 20), ("c", 30), ("d", 40)] {
            c.tournament_write("aro", u, "", s, 0, "", OP_NO_OVERRIDE, now).unwrap();
        }
        let win = c.tournament_records_around("aro", "b", 3, now).unwrap();
        // desc order d,c,b,a; around b within 3 = d,c,b
        assert_eq!(win.iter().map(|r| r.owner_id.clone()).collect::<Vec<_>>(), vec!["d", "c", "b"]);
    }

    #[test]
    fn authoritative_gates_write_and_delete() {
        let c = CoreService::new();
        let now = 1000;
        let mut t = base("auth");
        t.authoritative = true;
        c.tournament_create(t, now).unwrap();
        assert_eq!(
            c.tournament_write("auth", "u1", "", 5, 0, "", OP_SET, now).unwrap_err(),
            "authoritative"
        );
        assert_eq!(c.tournament_record_delete("auth", "u1", now).unwrap_err(), "authoritative");
        assert_eq!(
            c.tournament_record_delete("ghost", "u1", now).unwrap_err(),
            "tournament-not-found"
        );
    }

    #[test]
    fn write_outside_duration_and_record_delete() {
        let c = CoreService::new();
        // ended tournament: writes are rejected
        let mut t = base("gone");
        t.start_time = 100;
        t.duration = 100; // window 100..200
        c.tournament_create(t, 50).unwrap();
        assert_eq!(
            c.tournament_write("gone", "u1", "", 5, 0, "", OP_SET, 5000).unwrap_err(),
            "outside-duration"
        );
        // live tournament: join + write + delete round trip, size bookkeeping
        let mut t2 = base("live");
        t2.join_required = true;
        t2.max_size = 1;
        c.tournament_create(t2, 900).unwrap();
        c.tournament_join("live", "u1", "one", 1000).unwrap();
        c.tournament_write("live", "u1", "one", 7, 0, "", OP_SET, 1000).unwrap();
        let (recs, _) = c.tournament_records("live", &[], 0, "", 1000).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(c.tournament_record_delete("live", "u1", 1000).unwrap(), ());
        let (recs, _) = c.tournament_records("live", &[], 0, "", 1000).unwrap();
        assert_eq!(recs.len(), 0);
        // the size came back down, so another join fits again
        c.tournament_join("live", "u2", "two", 1000).unwrap();
        // deleting a record the owner never wrote is a silent success
        assert_eq!(c.tournament_record_delete("live", "ghost", 1000).unwrap(), ());
    }

    #[test]
    fn records_list_and_around_end_gates() {
        let c = CoreService::new();
        let mut t = base("win");
        t.end_time = 2000;
        c.tournament_create(t, 1000).unwrap();
        c.tournament_write("win", "u1", "", 5, 0, "", OP_SET, 1000).unwrap();
        // records listing after the end time → outside-duration
        assert_eq!(c.tournament_records("win", &[], 0, "", 2001).unwrap_err(), "outside-duration");
        // the haystack after expiry → empty list, not an error
        assert!(c.tournament_records_around("win", "u1", 10, 2001).unwrap().is_empty());
        // before the end → records visible
        assert_eq!(c.tournament_records("win", &[], 0, "", 1500).unwrap().0.len(), 1);
        assert_eq!(c.tournament_records_around("win", "u1", 10, 1500).unwrap().len(), 1);
    }
}